#![forbid(unsafe_code)]

//! Pure-Rust headless charting engine and the built-in indicators.

pub mod engine;
pub mod indicators;
pub mod panes;
pub mod replay;
pub mod scale;
pub mod series;
pub mod timeframe;
pub mod types;

pub use engine::{ChartEngine, ChartOptions, CrosshairMode, PriceScalePosition};
pub use indicators::{
    ActiveIndicator, IndicatorDescriptor, IndicatorManager, IndicatorRegistry,
};
pub use panes::{PaneBounds, PaneLayout, PaneSpec};
pub use replay::{ReplayEngine, ReplayStatus};
pub use scale::{PriceScale, PriceScaleMode, TimeScale};
pub use series::{BarSeries, BarUpdateAction, compute_heikin_ashi, compute_renko};
pub use timeframe::{
    format_timeframe_label, normalize_timeframe, timeframe_to_ms, to_mt5_timeframe,
};
pub use types::{
    BandFill, ChartType, HLine, IndicatorOutput, InputKind, InputSchema, InputValue, LineStyle,
    Ohlcv, OverlayLine, PlotSeries, PlotStyle, Rgba, SymbolInfo, Wash,
};
