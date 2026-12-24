//! What the colour picker keeps while the app runs: the colours last picked, and the chooser
//! behind its "+".

use iced::Color;

use super::dialogs::Dialog;
use super::drawing_app::Popover;
use super::{App, Message};

/// Hue in degrees, saturation and brightness from 0 to 1.
pub type Hsv = [f32; 3];

/// The colours the row starts with.
const STARTERS: [&str; 5] = ["#2962ff", "#089981", "#f23645", "#ff9800", "#787b86"];

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Custom {
    pub hsv: Hsv,
    /// What is typed in its field, until Add or a drag.
    pub typed: Option<String>,
}

#[derive(Debug, Clone)]
pub struct Colours {
    /// Newest first; `shown` is the row, which stands still under the pointer until it is opened again.
    recent: Vec<String>,
    pub shown: Vec<String>,
    pub custom: Option<Custom>,
    /// What is typed as the opacity.
    pub percent: Option<String>,
    open: Open,
}

type Open = (Option<&'static str>, Option<Popover>, Option<String>);

impl Default for Colours {
    fn default() -> Self {
        let recent: Vec<String> = STARTERS.map(String::from).to_vec();
        Self { shown: recent.clone(), recent, custom: None, percent: None, open: Open::default() }
    }
}

#[derive(Debug, Clone)]
pub enum ColourMsg {
    /// The "+": starts from this colour.
    Custom(Color),
    /// A drag in the chooser, and the message that paints with it.
    Drag(Hsv, Box<Message>),
    Typed(String),
    Add(String, Box<Message>),
    /// A colour of the grid or the row.
    Pick(String, Box<Message>),
    Percent(String, Option<Box<Message>>),
    Slide(Box<Message>),
}

/// `#rrggbb` of a colour, without its opacity.
pub fn hex6(c: Color) -> String {
    let [r, g, b, _] = c.into_rgba8();
    format!("#{r:02x}{g:02x}{b:02x}")
}

pub fn from_hsv([h, s, v]: Hsv) -> Color {
    let f = |n: f32| {
        let k = (n + h / 60.0) % 6.0;
        v - v * s * k.min(4.0 - k).clamp(0.0, 1.0)
    };
    Color::from_rgb(f(5.0), f(3.0), f(1.0))
}

/// A gray has no hue of its own and keeps `hue`.
pub fn to_hsv(c: Color, hue: f32) -> Hsv {
    let max = c.r.max(c.g).max(c.b);
    let d = max - c.r.min(c.g).min(c.b);
    let h = if d <= 0.0 {
        hue
    } else if max == c.r {
        60.0 * (((c.g - c.b) / d + 6.0) % 6.0)
    } else if max == c.g {
        60.0 * ((c.b - c.r) / d + 2.0)
    } else {
        60.0 * ((c.r - c.g) / d + 4.0)
    };
    [h, if max == 0.0 { 0.0 } else { d / max }, max]
}

/// The colour typed in the chooser, with or without its `#`.
pub fn typed_colour(text: &str) -> Option<Color> {
    let digits = text.trim().trim_start_matches('#');
    let full = match digits.len() {
        3 => digits.chars().flat_map(|c| [c, c]).collect(),
        6 => digits.to_string(),
        _ => return None,
    };
    let n = u32::from_str_radix(&full, 16).ok()?;
    Some(Color::from_rgb8((n >> 16) as u8, (n >> 8) as u8, n as u8))
}

impl App {
    /// Leaves the chooser when its picker closes or another one opens.
    pub(super) fn follow_picker(&mut self) {
        let open = match &self.dialog {
            Some(Dialog::Prefs(p)) => (p.open, self.drawing_ui.popover, None),
            Some(Dialog::Settings(d)) => (None, self.drawing_ui.popover, d.open.clone()),
            _ => (None, self.drawing_ui.popover, None),
        };
        if open != self.colours.open {
            self.colours = Colours { shown: self.colours.recent.clone(), recent: std::mem::take(&mut self.colours.recent), open, ..Colours::default() };
        }
    }

    fn keep_colour(&mut self, hex: String) {
        let recent = &mut self.colours.recent;
        recent.retain(|c| !c.eq_ignore_ascii_case(&hex));
        recent.insert(0, hex);
        recent.truncate(10);
    }

    /// Takes a picker's message; returns the one that paints.
    pub(super) fn update_colours(&mut self, m: ColourMsg) -> Option<Message> {
        match m {
            ColourMsg::Custom(from) => self.colours.custom = Some(Custom { hsv: to_hsv(from, 0.0), typed: None }),
            ColourMsg::Drag(hsv, paint) => {
                self.colours.custom = Some(Custom { hsv, typed: None });
                return Some(*paint);
            }
            ColourMsg::Typed(text) => {
                if let Some(c) = &mut self.colours.custom {
                    c.typed = Some(text);
                }
            }
            ColourMsg::Add(hex, paint) => {
                self.keep_colour(hex);
                self.colours.shown = self.colours.recent.clone();
                self.colours.custom = None;
                return Some(*paint);
            }
            ColourMsg::Pick(hex, paint) => {
                self.keep_colour(hex);
                return Some(*paint);
            }
            ColourMsg::Percent(text, paint) => {
                self.colours.percent = Some(text);
                return paint.map(|m| *m);
            }
            ColourMsg::Slide(paint) => {
                self.colours.percent = None;
                return Some(*paint);
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hsv_round_trips_and_a_gray_keeps_its_hue() {
        for hex in ["#2962ff", "#089981", "#f23645", "#ff9800", "#787b86", "#000000", "#ffffff", "#ff0080"] {
            assert_eq!(hex6(from_hsv(to_hsv(typed_colour(hex).unwrap(), 0.0))), hex);
        }
        assert_eq!(to_hsv(Color::from_rgb8(9, 9, 9), 200.0)[0], 200.0);
        assert_eq!(typed_colour("f80").map(hex6).as_deref(), Some("#ff8800"));
        assert!(typed_colour("#12345").is_none() && typed_colour("zzzzzz").is_none());
    }
}
