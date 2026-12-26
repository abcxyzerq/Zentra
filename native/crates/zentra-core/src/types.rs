use serde::{Deserialize, Serialize};

/// A single OHLCV candlestick / bar record.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Ohlcv {
    pub time_ms: i64,
    pub open: f64,
    pub high: f64,
    pub low: f64,
    pub close: f64,
    pub volume: f64,
}

impl Ohlcv {
    #[inline]
    pub fn is_bullish(&self) -> bool {
        self.close >= self.open
    }

    #[inline]
    pub fn typical_price(&self) -> f64 {
        (self.high + self.low + self.close) / 3.0
    }

    #[inline]
    pub fn hl2(&self) -> f64 {
        (self.high + self.low) * 0.5
    }
}

/// Instrument metadata used for formatting and tick snapping.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SymbolInfo {
    pub ticker: String,
    pub description: Option<String>,
    pub exchange: Option<String>,
    pub price_precision: u32,
    pub tick_size: f64,
}

impl Default for SymbolInfo {
    fn default() -> Self {
        Self {
            ticker: "SYMBOL".to_string(),
            description: None,
            exchange: None,
            price_precision: 2,
            tick_size: 0.01,
        }
    }
}

impl SymbolInfo {
    /// Formats a price using `self.price_precision`, returning `"—"` for non-finite values.
    pub fn format_price(&self, price: f64) -> String {
        if !price.is_finite() {
            return "—".to_string();
        }
        format!("{price:.prec$}", prec = self.price_precision as usize)
    }
}

/// Supported chart visualization types.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum ChartType {
    #[default]
    Candlestick,
    HollowCandle,
    Bar,
    Line,
    Area,
    Baseline,
    Columns,
    StepLine,
    HeikinAshi,
    Renko,
}

impl ChartType {
    pub const ALL: [ChartType; 10] = [
        ChartType::Candlestick,
        ChartType::HollowCandle,
        ChartType::Bar,
        ChartType::Line,
        ChartType::Area,
        ChartType::Baseline,
        ChartType::Columns,
        ChartType::StepLine,
        ChartType::HeikinAshi,
        ChartType::Renko,
    ];

    pub fn all() -> &'static [ChartType] {
        &Self::ALL
    }

    pub fn id(&self) -> &'static str {
        match self {
            ChartType::Candlestick => "candlestick",
            ChartType::HollowCandle => "hollow-candle",
            ChartType::Bar => "bar",
            ChartType::Line => "line",
            ChartType::Area => "area",
            ChartType::Baseline => "baseline",
            ChartType::Columns => "columns",
            ChartType::StepLine => "step-line",
            ChartType::HeikinAshi => "heikin-ashi",
            ChartType::Renko => "renko",
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            ChartType::Candlestick => "Candlestick",
            ChartType::HollowCandle => "Hollow Candle",
            ChartType::Bar => "Bar",
            ChartType::Line => "Line",
            ChartType::Area => "Area",
            ChartType::Baseline => "Baseline",
            ChartType::Columns => "Columns",
            ChartType::StepLine => "Step Line",
            ChartType::HeikinAshi => "Heikin Ashi",
            ChartType::Renko => "Renko",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        match id {
            "candlestick" | "candles" => Some(ChartType::Candlestick),
            "hollow-candle" | "hollow_candle" => Some(ChartType::HollowCandle),
            "bar" | "bars" | "ohlc" => Some(ChartType::Bar),
            "line" => Some(ChartType::Line),
            "area" => Some(ChartType::Area),
            "baseline" => Some(ChartType::Baseline),
            "columns" | "column" => Some(ChartType::Columns),
            "step-line" | "step_line" | "stepline" => Some(ChartType::StepLine),
            "heikin-ashi" | "heikin_ashi" | "heikinashi" => Some(ChartType::HeikinAshi),
            "renko" => Some(ChartType::Renko),
            _ => None,
        }
    }
}

/// Runtime value for an indicator input parameter.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum InputValue {
    Int(i64),
    Float(f64),
    Bool(bool),
    Str(String),
    Color(String),
}

impl InputValue {
    pub fn as_i64(&self) -> Option<i64> {
        match self {
            InputValue::Int(v) => Some(*v),
            InputValue::Float(v) if v.is_finite() => Some(*v as i64),
            _ => None,
        }
    }

    pub fn as_f64(&self) -> Option<f64> {
        match self {
            InputValue::Float(v) if v.is_finite() => Some(*v),
            InputValue::Int(v) => Some(*v as f64),
            _ => None,
        }
    }

    pub fn as_bool(&self) -> Option<bool> {
        match self {
            InputValue::Bool(v) => Some(*v),
            _ => None,
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            InputValue::Str(s) | InputValue::Color(s) => Some(s.as_str()),
            _ => None,
        }
    }
}

/// Kind tag for an indicator input schema.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum InputKind {
    Int,
    Float,
    Bool,
    Select,
    Color,
    Source,
}

/// Schema describing one configurable indicator input parameter.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InputSchema {
    pub key: &'static str,
    pub title: &'static str,
    pub kind: InputKind,
    pub default: InputValue,
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub step: Option<f64>,
    pub options: Vec<&'static str>,
    /// The section it is listed under and what it is for, "" when it has none.
    pub group: &'static str,
    pub hint: &'static str,
}

impl InputSchema {
    pub fn int(
        key: &'static str,
        title: &'static str,
        default: i64,
        min: f64,
        max: f64,
        step: f64,
    ) -> Self {
        Self {
            key,
            title,
            kind: InputKind::Int,
            default: InputValue::Int(default),
            min: Some(min),
            max: Some(max),
            step: Some(step),
            options: Vec::new(),
            group: "",
            hint: "",
        }
    }

    pub fn float(
        key: &'static str,
        title: &'static str,
        default: f64,
        min: f64,
        max: f64,
        step: f64,
    ) -> Self {
        Self {
            key,
            title,
            kind: InputKind::Float,
            default: InputValue::Float(default),
            min: Some(min),
            max: Some(max),
            step: Some(step),
            options: Vec::new(),
            group: "",
            hint: "",
        }
    }

    pub fn bool(key: &'static str, title: &'static str, default: bool) -> Self {
        Self {
            key,
            title,
            kind: InputKind::Bool,
            default: InputValue::Bool(default),
            min: None,
            max: None,
            step: None,
            options: Vec::new(),
            group: "",
            hint: "",
        }
    }

    pub fn select(
        key: &'static str,
        title: &'static str,
        default: &'static str,
        options: Vec<&'static str>,
    ) -> Self {
        Self {
            key,
            title,
            kind: InputKind::Select,
            default: InputValue::Str(default.to_string()),
            min: None,
            max: None,
            step: None,
            options,
            group: "",
            hint: "",
        }
    }

    pub fn color(key: &'static str, title: &'static str, default: &'static str) -> Self {
        Self {
            key,
            title,
            kind: InputKind::Color,
            default: InputValue::Color(default.to_string()),
            min: None,
            max: None,
            step: None,
            options: Vec::new(),
            group: "",
            hint: "",
        }
    }

    pub fn source(key: &'static str, title: &'static str, default: &'static str) -> Self {
        Self {
            key,
            title,
            kind: InputKind::Source,
            default: InputValue::Str(default.to_string()),
            min: None,
            max: None,
            step: None,
            options: vec!["open", "high", "low", "close", "hl2", "hlc3", "ohlc4"],
            group: "",
            hint: "",
        }
    }
}

/// Visual plot style for an indicator output series.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum PlotStyle {
    #[default]
    Line,
    Histogram,
    Area,
    Circles,
    Cross,
    StepLine,
    Columns,
    /// A triangle clear over the value, pointing up.
    MarkAbove,
    /// A triangle clear under the value, pointing down.
    MarkBelow,
}

/// Stroke dash style for lines, plots, and horizontal reference levels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum LineStyle {
    #[default]
    Solid,
    Dashed,
    Dotted,
}

/// Red, green, blue, alpha.
pub type Rgba = [u8; 4];

/// One computed output series emitted by an indicator.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlotSeries {
    pub id: String,
    pub title: String,
    pub style: PlotStyle,
    pub color: String,
    pub line_width: f32,
    pub line_style: LineStyle,
    pub values: Vec<Option<f64>>,
    pub colors: Option<Vec<Option<Rgba>>>,
    pub offset: i32,
    /// Drawn in its pane; it counts for the scale either way, and fills may end on it.
    pub pane: bool,
    /// Its value stands beside the indicator's name.
    pub legend: bool,
}

impl PlotSeries {
    pub fn line(
        id: impl Into<String>,
        title: impl Into<String>,
        color: impl Into<String>,
        values: Vec<Option<f64>>,
    ) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            style: PlotStyle::Line,
            color: color.into(),
            line_width: 1.5,
            line_style: LineStyle::Solid,
            values,
            colors: None,
            offset: 0,
            pane: true,
            legend: true,
        }
    }

    pub fn histogram(
        id: impl Into<String>,
        title: impl Into<String>,
        color: impl Into<String>,
        values: Vec<Option<f64>>,
        colors: Option<Vec<Option<Rgba>>>,
    ) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            style: PlotStyle::Histogram,
            color: color.into(),
            line_width: 1.0,
            line_style: LineStyle::Solid,
            values,
            colors,
            offset: 0,
            pane: true,
            legend: true,
        }
    }
}

/// An overlay segment connecting two coordinates (used by ZigZag, trendlines, etc.).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OverlayLine {
    pub id: String,
    pub x1: f64,
    pub y1: f64,
    pub x2: f64,
    pub y2: f64,
    pub x_is_time: bool,
    pub color: String,
    pub width: f32,
    pub style: LineStyle,
}

/// A horizontal reference line emitted by an indicator (e.g., RSI 70/30).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HLine {
    pub id: String,
    pub price: f64,
    pub color: String,
    pub style: LineStyle,
    pub label: Option<String>,
}

/// A shaded region between two plot series emitted by the same indicator.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BandFill {
    pub id: String,
    pub upper_plot_id: String,
    pub lower_plot_id: String,
    pub color: String,
    /// Per bar, in place of `color`.
    pub colors: Option<Vec<Option<Rgba>>>,
    /// Per bar, in place of both.
    pub gradient: Option<Vec<Option<Wash>>>,
}

/// One bar's fill, from the colour at one price to the colour at another.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Wash {
    pub top: f64,
    pub bottom: f64,
    pub top_color: Rgba,
    pub bottom_color: Rgba,
}

/// Full output produced by computing an indicator on a bar slice.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct IndicatorOutput {
    pub plots: Vec<PlotSeries>,
    pub hlines: Vec<HLine>,
    pub bands: Vec<BandFill>,
    pub lines: Vec<OverlayLine>,
}
