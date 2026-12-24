use serde::{Deserialize, Serialize};

/// Vertical price axis scaling mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum PriceScaleMode {
    #[default]
    Linear,
    Logarithmic,
    Percentage,
    Indexed,
}

/// Vertical coordinate mapper between prices and pane pixel Y coordinates.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PriceScale {
    pub mode: PriceScaleMode,
    pub inverted: bool,
    pub auto_scale: bool,
    pub margin_top: f64,
    pub margin_bottom: f64,
    pub min: f64,
    pub max: f64,
    pub base_value: f64,
}

impl Default for PriceScale {
    fn default() -> Self {
        Self {
            mode: PriceScaleMode::Linear,
            inverted: false,
            auto_scale: true,
            margin_top: 0.08,
            margin_bottom: 0.08,
            min: 0.0,
            max: 100.0,
            base_value: 100.0,
        }
    }
}

impl PriceScale {
    pub fn new(mode: PriceScaleMode) -> Self {
        Self {
            mode,
            ..Self::default()
        }
    }

    /// Fits the scale to `[min_price, max_price]` with top/bottom margins.
    ///
    /// Handles flat ranges by expanding symmetrically and enforces a strictly positive
    /// floor in `Logarithmic` mode.
    pub fn fit(&mut self, min_price: f64, max_price: f64) {
        if !min_price.is_finite() || !max_price.is_finite() {
            return;
        }
        let mut lo = min_price.min(max_price);
        let mut hi = min_price.max(max_price);

        if self.mode == PriceScaleMode::Logarithmic {
            const LOG_FLOOR: f64 = 1e-6;
            lo = lo.max(LOG_FLOOR);
            hi = hi.max(LOG_FLOOR * 10.0);
        }

        let mut span = hi - lo;
        if span <= lo.abs().max(hi.abs()) * 1e-12 {
            let pad = if lo == 0.0 { 1.0 } else { lo.abs() * 0.1 };
            lo -= pad;
            hi += pad;
            if self.mode == PriceScaleMode::Logarithmic {
                lo = lo.max(1e-6);
            }
            span = hi - lo;
        }

        let mt = self.margin_top.clamp(0.0, 0.45);
        let mb = self.margin_bottom.clamp(0.0, 0.45);
        let usable = (1.0 - mt - mb).max(0.1);
        let full_span = span / usable;

        if self.mode == PriceScaleMode::Logarithmic {
            let l_lo = lo.ln();
            let l_hi = hi.ln();
            let l_span = (l_hi - l_lo).max(1e-9);
            let l_full = l_span / usable;
            self.min = (l_lo - l_full * mb).exp().max(1e-9);
            self.max = (l_hi + l_full * mt).exp();
        } else {
            self.min = lo - full_span * mb;
            self.max = hi + full_span * mt;
        }
    }

    #[inline]
    fn to_internal(&self, price: f64) -> f64 {
        match self.mode {
            PriceScaleMode::Linear => price,
            PriceScaleMode::Logarithmic => price.max(1e-9).ln(),
            PriceScaleMode::Percentage => {
                let base = if self.base_value.abs() > 1e-12 {
                    self.base_value
                } else {
                    1.0
                };
                ((price - base) / base) * 100.0
            }
            PriceScaleMode::Indexed => {
                let base = if self.base_value.abs() > 1e-12 {
                    self.base_value
                } else {
                    1.0
                };
                (price / base) * 100.0
            }
        }
    }

    #[inline]
    fn decode_internal(&self, val: f64) -> f64 {
        match self.mode {
            PriceScaleMode::Linear => val,
            PriceScaleMode::Logarithmic => val.exp(),
            PriceScaleMode::Percentage => {
                let base = if self.base_value.abs() > 1e-12 {
                    self.base_value
                } else {
                    1.0
                };
                base * (1.0 + val / 100.0)
            }
            PriceScaleMode::Indexed => {
                let base = if self.base_value.abs() > 1e-12 {
                    self.base_value
                } else {
                    1.0
                };
                base * (val / 100.0)
            }
        }
    }

    /// Maps a price to a pane pixel Y coordinate.
    pub fn price_to_y(&self, price: f64, pane_top: f32, pane_height: f32) -> f32 {
        let h = pane_height.max(1.0) as f64;
        let lo = self.to_internal(self.min);
        let hi = self.to_internal(self.max);
        let span = (hi - lo).max(1e-12);
        let v = self.to_internal(price);
        let norm = (v - lo) / span;
        let ratio = if self.inverted { norm } else { 1.0 - norm };
        (pane_top as f64 + ratio * h) as f32
    }

    /// Maps a pane pixel Y coordinate back to a price.
    pub fn y_to_price(&self, y: f32, pane_top: f32, pane_height: f32) -> f64 {
        let h = pane_height.max(1.0) as f64;
        let lo = self.to_internal(self.min);
        let hi = self.to_internal(self.max);
        let span = (hi - lo).max(1e-12);
        let ratio = (y as f64 - pane_top as f64) / h;
        let norm = if self.inverted { ratio } else { 1.0 - ratio };
        self.decode_internal(lo + norm * span)
    }

    /// Zooms the vertical scale around `anchor_ratio` (0.0 = bottom, 1.0 = top).
    pub fn zoom(&mut self, factor: f64, anchor_ratio: f64) {
        if !factor.is_finite() || factor <= 0.0 {
            return;
        }
        let anchor = anchor_ratio.clamp(0.0, 1.0);
        let lo = self.to_internal(self.min);
        let hi = self.to_internal(self.max);
        let span = (hi - lo).max(1e-12);
        let anchor_val = lo + span * anchor;
        let new_span = (span * factor).clamp(1e-9, 1e15);
        let new_lo = anchor_val - new_span * anchor;
        let new_hi = new_lo + new_span;
        self.min = self.decode_internal(new_lo);
        self.max = self.decode_internal(new_hi);
        self.auto_scale = false;
    }

    /// Pans the vertical scale by `delta_y` pixels.
    pub fn pan(&mut self, delta_y: f32, pane_height: f32) {
        let h = pane_height.max(1.0) as f64;
        let lo = self.to_internal(self.min);
        let hi = self.to_internal(self.max);
        let span = (hi - lo).max(1e-12);
        let dir = if self.inverted { -1.0 } else { 1.0 };
        let shift = (delta_y as f64 / h) * span * dir;
        self.min = self.decode_internal(lo + shift);
        self.max = self.decode_internal(hi + shift);
        self.auto_scale = false;
    }

    /// Computes evenly spaced 1-2-5 "nice" tick values within the current scale range.
    pub fn nice_ticks(&self, pane_height: f32) -> Vec<f64> {
        let count = (f64::from(pane_height) / 50.0).round().clamp(2.0, 16.0);
        let (lo, hi) = (self.min.min(self.max), self.min.max(self.max));
        if self.is_wide() {
            let decades = lo.log10().floor() as i32..=hi.log10().ceil() as i32;
            return decades.flat_map(|e| [1.0, 2.0, 5.0].map(|m| m * 10f64.powi(e))).filter(|v| *v >= lo && *v <= hi).collect();
        }
        let step = nice_step((hi - lo) / count);
        let first = (lo / step).ceil();
        let steps = ((hi / step - first) + 1e-6).floor();
        if !(0.0..1000.0).contains(&steps) {
            return Vec::new();
        }
        (0..=steps as usize).map(|i| (first + i as f64) * step + 0.0).collect()
    }

    /// A logarithmic scale over more than about a decade, where a step suits no two prices.
    pub fn is_wide(&self) -> bool {
        self.mode == PriceScaleMode::Logarithmic && self.min > 0.0 && (self.max / self.min).log10() >= 1.1
    }
}

fn nice_step(raw: f64) -> f64 {
    let base = 10f64.powf(raw.log10().floor());
    let part = raw / base;
    let step = if part < 1.5 {
        1.0
    } else if part < 3.0 {
        2.0
    } else if part < 7.0 {
        5.0
    } else {
        10.0
    };
    step * base
}

/// Horizontal coordinate mapper between bar indices and plot pixel X coordinates.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TimeScale {
    /// Width of one bar slot in pixels (clamped `[1.5, 80.0]`).
    pub bar_spacing: f64,
    /// Bars of empty whitespace to the right of the latest bar.
    pub right_offset: f64,
}

impl Default for TimeScale {
    fn default() -> Self {
        Self {
            bar_spacing: 9.0,
            right_offset: 6.0,
        }
    }
}

impl TimeScale {
    pub const MIN_SPACING: f64 = 0.5;
    /// At least this many bars stay on screen, however far in or away the chart is moved.
    const MIN_VISIBLE: f64 = 2.0;

    fn max_spacing(plot_width: f32) -> f64 {
        (f64::from(plot_width) / Self::MIN_VISIBLE).max(Self::MIN_SPACING)
    }

    /// Maps a (possibly fractional) bar index to a plot pixel X coordinate.
    #[inline]
    pub fn index_to_x(&self, index: f64, bar_count: usize, plot_width: f32) -> f32 {
        let last_idx = bar_count.saturating_sub(1) as f64;
        let right_edge = plot_width as f64;
        let offset_from_last = last_idx + self.right_offset - index;
        (right_edge - offset_from_last * self.bar_spacing) as f32
    }

    /// Maps a plot pixel X coordinate back to a (possibly fractional) bar index.
    #[inline]
    pub fn x_to_index(&self, x: f32, bar_count: usize, plot_width: f32) -> f64 {
        let last_idx = bar_count.saturating_sub(1) as f64;
        let right_edge = plot_width as f64;
        let spacing = self.bar_spacing.max(Self::MIN_SPACING);
        last_idx + self.right_offset - (right_edge - x as f64) / spacing
    }

    /// Returns the inclusive clamped `[from, to]` visible bar index range.
    pub fn visible_range(&self, bar_count: usize, plot_width: f32) -> (usize, usize) {
        if bar_count == 0 {
            return (0, 0);
        }
        let max_idx = bar_count - 1;
        let left_idx = self.x_to_index(0.0, bar_count, plot_width).floor();
        let right_idx = self.x_to_index(plot_width, bar_count, plot_width).ceil();
        let from = (left_idx.max(0.0) as usize).min(max_idx);
        let to = (right_idx.max(0.0) as usize).min(max_idx);
        if from > to {
            (to, to)
        } else {
            (from, to)
        }
    }

    /// Pans horizontally by `delta_x` pixels (positive drags content right, revealing older history).
    pub fn pan_px(&mut self, delta_x: f32) {
        let spacing = self.bar_spacing.max(Self::MIN_SPACING);
        self.right_offset -= delta_x as f64 / spacing;
    }

    /// Clamps `right_offset` so bars cannot be dragged completely off screen.
    pub fn clamp_offset(&mut self, bar_count: usize, plot_width: f32) {
        if bar_count == 0 || plot_width <= 0.0 {
            return;
        }
        let spacing = self.bar_spacing.max(Self::MIN_SPACING);
        let least = Self::MIN_VISIBLE.min(bar_count as f64);
        let min_offset = least - bar_count as f64;
        let max_offset = (f64::from(plot_width) / spacing - (least - 1.0)).max(min_offset);
        self.right_offset = self.right_offset.clamp(min_offset, max_offset);
    }

    /// Zooms the time scale around `anchor_x`, keeping the bar under `anchor_x` stationary.
    pub fn zoom_at(&mut self, factor: f64, anchor_x: f32, bar_count: usize, plot_width: f32) {
        if !factor.is_finite() || factor <= 0.0 {
            return;
        }
        let anchor_index = self.x_to_index(anchor_x, bar_count, plot_width);
        let new_spacing = (self.bar_spacing * factor).clamp(Self::MIN_SPACING, Self::max_spacing(plot_width));
        self.bar_spacing = new_spacing;
        let last_idx = bar_count.saturating_sub(1) as f64;
        self.right_offset = anchor_index - last_idx + (plot_width as f64 - anchor_x as f64) / new_spacing;
    }

    /// Adjusts `bar_spacing` and `right_offset` so all bars fit inside `plot_width`.
    pub fn fit_content(&mut self, bar_count: usize, plot_width: f32) {
        if bar_count == 0 || plot_width <= 0.0 {
            return;
        }
        let target_bars = (bar_count as f64) + 2.0;
        self.bar_spacing = (plot_width as f64 / target_bars).clamp(Self::MIN_SPACING, Self::max_spacing(plot_width));
        self.right_offset = 1.0;
    }
}
