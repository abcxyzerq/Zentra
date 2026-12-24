use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{Map, Value};

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Anchor {
    #[serde(rename = "time", deserialize_with = "millis")]
    pub time_ms: i64,
    pub price: f64,
}

fn millis<'de, D: Deserializer<'de>>(d: D) -> Result<i64, D::Error> {
    Ok(f64::deserialize(d)?.round() as i64)
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Level {
    pub value: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub visible: Option<bool>,
    /// A name shown with the level.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
}

macro_rules! style {
    ($($field:ident: $ty:ty),* $(,)?) => {
        #[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
        #[serde(rename_all = "camelCase", default)]
        pub struct DrawingStyle {
            $(#[serde(skip_serializing_if = "Option::is_none")] pub $field: Option<$ty>,)*
            #[serde(flatten)]
            pub extra: Map<String, Value>,
        }

        impl DrawingStyle {
            /// Fields set in `over` replace the ones set here.
            pub fn merged(&self, over: &DrawingStyle) -> DrawingStyle {
                let mut extra = self.extra.clone();
                extra.extend(over.extra.clone());
                DrawingStyle {
                    $($field: over.$field.clone().or_else(|| self.$field.clone()),)*
                    extra,
                }
            }
        }
    };
}

style! {
    color: String,
    line_width: f64,
    line_style: String,
    fill_color: String,
    fill_opacity: f64,
    text: String,
    text_color: String,
    font_size: f64,
    bold: bool,
    italic: bool,
    extend_left: bool,
    extend_right: bool,
    show_labels: bool,
    show_prices: bool,
    show_midline: bool,
    levels: Vec<Level>,
    profit_color: String,
    stop_color: String,
    account_size: f64,
    risk_percent: f64,
    vwap_bands: bool,
    vp_rows: u32,
    choice: String,
    mach: f64,
    marker_size: f64,
    arrow_left: bool,
    arrow_right: bool,
    middle_point: bool,
    price_labels: bool,
    stat_price: bool,
    stat_percent: bool,
    stat_bars: bool,
    stat_time: bool,
    stat_angle: bool,
    stats_position: String,
    always_show_stats: bool,
    show_date: bool,
    mid_color: String,
    mid_style: String,
    mid_width: f64,
    show_on: Vec<String>,
}

fn main_pane() -> String {
    "main".to_string()
}

fn yes() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Drawing {
    pub id: String,
    #[serde(rename = "type")]
    pub tool: String,
    #[serde(default = "main_pane")]
    pub pane_id: String,
    pub anchors: Vec<Anchor>,
    #[serde(default)]
    pub style: DrawingStyle,
    #[serde(default)]
    pub locked: bool,
    #[serde(default = "yes")]
    pub visible: bool,
    #[serde(default)]
    pub z_order: f64,
    /// Over the candles, or behind them. Not set: where its tool starts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub over: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub meta: Option<Value>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Drawing {
    /// Whether it lies over the candles: only what replaces them starts there.
    pub fn over(&self) -> bool {
        self.over.unwrap_or(self.tool == "magnifier")
    }

    pub fn new(tool: &str, anchors: Vec<Anchor>) -> Self {
        Drawing {
            id: String::new(),
            tool: tool.to_string(),
            pane_id: main_pane(),
            anchors,
            style: DrawingStyle::default(),
            locked: false,
            visible: true,
            z_order: 0.0,
            over: None,
            meta: None,
            extra: Map::new(),
        }
    }
}

/// `{ "version": 1, "drawings": [...] }`, entries kept raw so one bad entry never blocks the rest.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Document {
    pub version: u32,
    pub drawings: Vec<Value>,
}
