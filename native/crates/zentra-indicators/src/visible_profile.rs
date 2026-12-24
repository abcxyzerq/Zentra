//! A volume profile of the bars on screen. The indicator only holds its settings: the chart
//! counts the rows again for the range it draws.

use crate::shared::{color, Values};
use crate::{Context, Indicator, Input, Inputs, Output};

pub const TYPE: &str = "vpvr";

pub fn inputs() -> Vec<Input> {
    vec![
        Input::int("rows", "Rows", 24).range(2.0, 400.0),
        Input::int("widthPct", "Width %", 30).range(5.0, 90.0).tip("Panel width the largest row occupies."),
        Input::color("upColor", "Up color", color::BLUE),
        Input::color("downColor", "Down color", color::RED),
        Input::bool("showPoc", "Point of control", true),
        Input::int("valueAreaPct", "Value area %", 70).range(0.0, 100.0),
    ]
}

#[derive(Debug, Clone, PartialEq)]
pub struct VisibleProfile {
    pub rows: usize,
    /// The largest row's share of the pane's width.
    pub width: f64,
    pub up_color: String,
    pub down_color: String,
    pub poc: bool,
    pub value_area: f64,
}

#[derive(Debug, Default)]
pub struct Visible(Option<VisibleProfile>);

impl Indicator for Visible {
    fn set_inputs(&mut self, given: &Inputs, _timeframe: &str) {
        let v = Values::new(given, &inputs());
        self.0 = Some(VisibleProfile {
            rows: v.count("rows", 2.0).min(400),
            width: (v.n("widthPct") / 100.0).clamp(0.05, 0.9),
            up_color: v.s("upColor"),
            down_color: v.s("downColor"),
            poc: v.b("showPoc"),
            value_area: (v.n("valueAreaPct") / 100.0).clamp(0.0, 1.0),
        });
    }

    fn update(&mut self, _ctx: &Context) -> Output {
        Output { visible: self.0.clone(), ..Output::default() }
    }
}
