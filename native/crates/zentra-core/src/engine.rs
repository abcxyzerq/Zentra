use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::indicators::IndicatorManager;
use crate::panes::PaneLayout;
use crate::replay::ReplayEngine;
use crate::scale::{PriceScale, PriceScaleMode, TimeScale};
use crate::series::{BarSeries, BarUpdateAction, compute_heikin_ashi, compute_renko};
use crate::timeframe::normalize_timeframe;
use crate::types::{ChartType, Ohlcv, PlotStyle, SymbolInfo};

/// Crosshair snapping mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum CrosshairMode {
    #[default]
    Normal,
    Magnet,
    Hidden,
}

/// Side of the chart where the price axis is rendered.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum PriceScalePosition {
    #[default]
    Right,
    Left,
}

/// Persistent display and behavior options for a chart instance.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ChartOptions {
    pub theme: String,
    pub timezone: String,
    pub price_scale_mode: PriceScaleMode,
    pub price_scale_position: PriceScalePosition,
    pub price_scale_inverted: bool,
    pub grid_vert: bool,
    pub grid_horz: bool,
    pub session_breaks: bool,
    pub show_last_price_line: bool,
    /// Prices and times along the axes.
    pub axis_labels: bool,
    /// The last price on its axis tag, and the time left in the bar under it.
    pub last_price_label: bool,
    pub countdown: bool,
    pub include_overlays_in_autoscale: bool,
    pub crosshair_mode: CrosshairMode,
}

impl Default for ChartOptions {
    fn default() -> Self {
        Self {
            theme: "dark".to_string(),
            timezone: "UTC".to_string(),
            price_scale_mode: PriceScaleMode::Linear,
            price_scale_position: PriceScalePosition::Right,
            price_scale_inverted: false,
            grid_vert: true,
            grid_horz: true,
            session_breaks: false,
            show_last_price_line: true,
            axis_labels: true,
            last_price_label: true,
            countdown: true,
            include_overlays_in_autoscale: true,
            crosshair_mode: CrosshairMode::Normal,
        }
    }
}

/// Top-level headless charting engine combining bars, scales, panes, replay, and indicators.
#[derive(Debug)]
pub struct ChartEngine {
    pub series: BarSeries,
    pub symbol: SymbolInfo,
    pub timeframe: String,
    pub chart_type: ChartType,
    pub time_scale: TimeScale,
    pub price_scales: HashMap<String, PriceScale>,
    pub panes: PaneLayout,
    pub replay: ReplayEngine,
    pub indicators: IndicatorManager,
    pub options: ChartOptions,
    renko_box_size: Option<f64>,
    cached_display_bars: Vec<Ohlcv>,
}

impl Default for ChartEngine {
    fn default() -> Self {
        Self::new(SymbolInfo::default(), "60")
    }
}

impl ChartEngine {
    pub fn new(symbol: SymbolInfo, timeframe: &str) -> Self {
        let mut price_scales = HashMap::new();
        price_scales.insert("main".to_string(), PriceScale::default());
        Self {
            series: BarSeries::new(),
            symbol,
            timeframe: normalize_timeframe(timeframe),
            chart_type: ChartType::Candlestick,
            time_scale: TimeScale::default(),
            price_scales,
            panes: PaneLayout::new(),
            replay: ReplayEngine::new(),
            indicators: IndicatorManager::new(),
            options: ChartOptions::default(),
            renko_box_size: None,
            cached_display_bars: Vec::new(),
        }
    }

    pub fn set_timeframe(&mut self, tf: &str) {
        self.timeframe = normalize_timeframe(tf);
    }

    pub fn set_chart_type(&mut self, chart_type: ChartType) {
        if self.chart_type != chart_type {
            self.chart_type = chart_type;
            self.rebuild_display_cache();
            self.recompute_indicators();
        }
    }

    pub fn set_renko_box_size(&mut self, box_size: Option<f64>) {
        self.renko_box_size = box_size;
        if self.chart_type == ChartType::Renko {
            self.rebuild_display_cache();
            self.recompute_indicators();
        }
    }

    pub fn remove_indicator_pane(&mut self, pane_id: &str) {
        if self.panes.remove_pane(pane_id) {
            self.price_scales.remove(pane_id);
        }
    }

    fn rebuild_display_cache(&mut self) {
        let vis = self.replay.visible_bars(self.series.bars());
        self.cached_display_bars = match self.chart_type {
            ChartType::HeikinAshi => compute_heikin_ashi(vis),
            ChartType::Renko => compute_renko(vis, self.renko_box_size),
            _ => Vec::new(),
        };
    }

    /// Recomputes all active indicators against the current display/visible bars.
    pub fn recompute_indicators(&mut self) {
        if self.chart_type == ChartType::Renko {
            self.indicators.recompute_all(&self.cached_display_bars);
        } else {
            let vis = self.replay.visible_bars(self.series.bars());
            self.indicators.recompute_all(vis);
        }
    }

    pub fn set_bars(&mut self, bars: Vec<Ohlcv>) {
        self.series.set_bars(bars);
        self.rebuild_display_cache();
        self.recompute_indicators();
    }

    /// Updates the bar series, display cache, and history-scroll lock without recomputing indicators.
    pub fn update_bar_series_only(&mut self, bar: Ohlcv) -> BarUpdateAction {
        let action = self.series.update_bar(bar);
        if action != BarUpdateAction::Ignored {
            if action == BarUpdateAction::Appended && self.time_scale.right_offset < 0.0 {
                self.time_scale.right_offset -= 1.0;
            }
            self.rebuild_display_cache();
        }
        action
    }

    pub fn update_bar(&mut self, bar: Ohlcv) -> BarUpdateAction {
        let action = self.update_bar_series_only(bar);
        if action != BarUpdateAction::Ignored {
            self.recompute_indicators();
        }
        action
    }

    pub fn prepend_bars(&mut self, older: Vec<Ohlcv>) -> usize {
        let added = self.series.prepend_bars(older);
        if added > 0 {
            if self.replay.is_active() {
                self.replay.shift_cursor(added);
            }
            self.rebuild_display_cache();
            self.recompute_indicators();
        }
        added
    }

    /// Returns the raw bars currently visible (honoring active replay cursor).
    #[inline]
    pub fn visible_bars(&self) -> &[Ohlcv] {
        self.replay.visible_bars(self.series.bars())
    }

    /// Zero-copy slice of display bars (`cached_display_bars` for Heikin-Ashi / Renko, else `visible_bars()`).
    #[inline]
    pub fn display_bars_ref(&self) -> &[Ohlcv] {
        match self.chart_type {
            ChartType::HeikinAshi | ChartType::Renko => &self.cached_display_bars,
            _ => self.visible_bars(),
        }
    }

    /// Returns an owned copy of the bars to render for the current chart type.
    pub fn display_bars(&self) -> Vec<Ohlcv> {
        self.display_bars_ref().to_vec()
    }

    /// Returns the `PriceScale` for `pane_id`, creating a default if missing.
    pub fn price_scale_mut(&mut self, pane_id: &str) -> &mut PriceScale {
        self.price_scales
            .entry(pane_id.to_string())
            .or_insert_with(|| {
                let mut ps = PriceScale::default();
                if pane_id == "main" {
                    ps.mode = self.options.price_scale_mode;
                    ps.inverted = self.options.price_scale_inverted;
                }
                ps
            })
    }

    /// Auto-fits the `"main"` and oscillator pane price scales to the currently visible range.
    pub fn auto_fit_scales(&mut self, plot_width: f32, _plot_height: f32) {
        let disp: &[Ohlcv] = match self.chart_type {
            ChartType::HeikinAshi | ChartType::Renko => &self.cached_display_bars,
            _ => self.replay.visible_bars(self.series.bars()),
        };
        if disp.is_empty() {
            return;
        }
        self.time_scale.clamp_offset(disp.len(), plot_width);
        let (from, to) = self.time_scale.visible_range(disp.len(), plot_width);
        let slice = &disp[from..=to];

        let main_scale = self
            .price_scales
            .entry("main".to_string())
            .or_default();
        main_scale.mode = self.options.price_scale_mode;
        main_scale.inverted = self.options.price_scale_inverted;

        if main_scale.auto_scale {
            let mut lo = f64::INFINITY;
            let mut hi = f64::NEG_INFINITY;
            for b in slice {
                if b.low.is_finite() {
                    lo = lo.min(b.low);
                }
                if b.high.is_finite() {
                    hi = hi.max(b.high);
                }
            }
            if self.options.include_overlays_in_autoscale {
                for ind in self.indicators.list() {
                    if !ind.visible || ind.pane_id != "main" {
                        continue;
                    }
                    for plot in &ind.output.plots {
                        for idx in from..=to {
                            if let Some(Some(v)) = plot.values.get(idx)
                                && v.is_finite()
                            {
                                lo = lo.min(*v);
                                hi = hi.max(*v);
                            }
                        }
                    }
                }
            }
            if let Some(first) = slice.first() {
                main_scale.base_value = first.close;
            }
            if lo.is_finite() && hi.is_finite() {
                main_scale.fit(lo, hi);
            }
        }

        // Fit each non-main pane from its visible indicators.
        let pane_ids: Vec<String> = self
            .panes
            .panes()
            .iter()
            .filter(|p| p.id != "main")
            .map(|p| p.id.clone())
            .collect();

        // The whitespace set for the prices holds in every pane.
        let margins = self.price_scales.get("main").map(|s| (s.margin_top, s.margin_bottom));
        for pane_id in pane_ids {
            let scale = self.price_scales.entry(pane_id.clone()).or_default();
            if let Some(margins) = margins {
                (scale.margin_top, scale.margin_bottom) = margins;
            }
            if !scale.auto_scale {
                continue;
            }
            let mut lo = f64::INFINITY;
            let mut hi = f64::NEG_INFINITY;
            for ind in self.indicators.list() {
                if !ind.visible || ind.pane_id != pane_id {
                    continue;
                }
                for plot in &ind.output.plots {
                    if matches!(plot.style, PlotStyle::Columns | PlotStyle::Histogram) {
                        (lo, hi) = (lo.min(0.0), hi.max(0.0));
                    }
                    for idx in from..=to {
                        if let Some(Some(v)) = plot.values.get(idx)
                            && v.is_finite()
                        {
                            lo = lo.min(*v);
                            hi = hi.max(*v);
                        }
                    }
                }
                for hl in &ind.output.hlines {
                    if hl.price.is_finite() {
                        lo = lo.min(hl.price);
                        hi = hi.max(hl.price);
                    }
                }
            }
            if lo.is_finite() && hi.is_finite() {
                scale.fit(lo, hi);
            }
        }
    }
}
