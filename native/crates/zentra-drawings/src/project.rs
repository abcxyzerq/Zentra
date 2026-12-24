//! Conversion between time/price and the pixels of one pane.

use zentra_core::{ChartEngine, Ohlcv, PriceScale, PriceScaleMode, TimeScale, timeframe_to_ms};

use crate::geometry::{Pt, Rect, pt};
use crate::model::Anchor;

#[derive(Debug, Clone, PartialEq)]
pub struct PaneRect {
    pub id: String,
    pub rect: Rect,
}

/// The chart as drawings see it: the engine plus the plot rectangle of every pane.
pub struct Chart<'a> {
    pub engine: &'a ChartEngine,
    pub panes: Vec<PaneRect>,
}

impl<'a> Chart<'a> {
    pub fn view(&self, pane_id: &str) -> Option<View<'a>> {
        let pane = self.panes.iter().find(|p| p.id == pane_id)?;
        let e = self.engine;
        Some(View {
            bars: e.display_bars_ref(),
            source: e.visible_bars(),
            interval: timeframe_to_ms(&e.timeframe) as f64,
            time_scale: e.time_scale.clone(),
            scale: e.price_scales.get(pane_id).cloned().unwrap_or_default(),
            rect: pane.rect,
            bottom: self.panes.iter().map(|p| p.rect.bottom()).fold(0.0, f64::max),
            timezone: &e.options.timezone,
            main: pane_id == "main",
            precision: e.symbol.price_precision.min(8) as usize,
            tick: if e.symbol.tick_size > 0.0 { e.symbol.tick_size } else { 0.01 },
        })
    }

    pub fn pane_at(&self, p: Pt) -> Option<&str> {
        self.panes.iter().find(|x| x.rect.contains(p)).map(|x| x.id.as_str())
    }
}

pub struct View<'a> {
    /// Bars on screen (bricks or averaged candles for those chart types).
    pub bars: &'a [Ohlcv],
    /// Real market bars, cut at the replay position.
    pub source: &'a [Ohlcv],
    pub interval: f64,
    pub time_scale: TimeScale,
    pub scale: PriceScale,
    pub rect: Rect,
    /// Lower edge of the lowest pane.
    pub bottom: f64,
    pub timezone: &'a str,
    pub main: bool,
    pub precision: usize,
    pub tick: f64,
}

impl View<'_> {
    /// Bar time made strictly increasing: bricks sharing a timestamp are 1 ms apart.
    fn bar_time(&self, i: usize) -> f64 {
        let t = self.bars[i].time_ms;
        // Only bars that share a time (bricks) need the search for the first of them.
        let first = if i == 0 || self.bars[i - 1].time_ms < t { i } else { self.bars[..i].partition_point(|b| b.time_ms < t) };
        (t + (i - first) as i64) as f64
    }

    pub fn index_of_time(&self, time_ms: i64) -> f64 {
        let n = self.bars.len();
        if n == 0 {
            return 0.0;
        }
        let t = time_ms as f64;
        let (first, last) = (self.bar_time(0), self.bar_time(n - 1));
        if t <= first {
            return (t - first) / self.interval;
        }
        if t >= last {
            return (n - 1) as f64 + (t - last) / self.interval;
        }
        let (mut lo, mut hi) = (0, n - 1);
        while hi - lo > 1 {
            let mid = (lo + hi) / 2;
            if self.bar_time(mid) <= t {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        let (a, b) = (self.bar_time(lo), self.bar_time(hi));
        lo as f64 + (t - a) / (b - a)
    }

    pub fn time_of_index(&self, index: f64) -> i64 {
        let n = self.bars.len();
        if n == 0 {
            return 0;
        }
        let last = (n - 1) as f64;
        let t = if index <= 0.0 {
            self.bar_time(0) + index * self.interval
        } else if index >= last {
            self.bar_time(n - 1) + (index - last) * self.interval
        } else {
            let i = index.floor() as usize;
            let a = self.bar_time(i);
            a + (self.bar_time(i + 1) - a) * (index - i as f64)
        };
        t.round() as i64
    }

    pub fn x_of_index(&self, index: f64) -> f64 {
        let last = self.bars.len().saturating_sub(1) as f64;
        self.rect.x + self.rect.w - (last + self.time_scale.right_offset - index) * self.time_scale.bar_spacing
    }

    pub fn index_at_x(&self, x: f64) -> f64 {
        let last = self.bars.len().saturating_sub(1) as f64;
        let spacing = self.time_scale.bar_spacing.max(TimeScale::MIN_SPACING);
        last + self.time_scale.right_offset - (self.rect.x + self.rect.w - x) / spacing
    }

    pub fn x(&self, time_ms: i64) -> f64 {
        self.x_of_index(self.index_of_time(time_ms))
    }

    pub fn y(&self, price: f64) -> f64 {
        f64::from(self.scale.price_to_y(price, self.rect.y as f32, self.rect.h as f32))
    }

    pub fn price_at(&self, y: f64) -> f64 {
        self.scale.y_to_price(y as f32, self.rect.y as f32, self.rect.h as f32)
    }

    pub fn point(&self, a: Anchor) -> Pt {
        pt(self.x(a.time_ms), self.y(a.price))
    }

    pub fn anchor(&self, p: Pt) -> Anchor {
        Anchor { time_ms: self.time_of_index(self.index_at_x(p.x)), price: self.price_at(p.y) }
    }

    /// The same on the nearest bar, where the crosshair's line stands: an edge placed under the
    /// crosshair then lines up with it.
    pub fn bar_anchor(&self, p: Pt) -> Anchor {
        Anchor { time_ms: self.time_of_index(self.index_at_x(p.x).round()), price: self.price_at(p.y) }
    }

    pub fn price_label(&self, price: f64) -> String {
        let base = if self.scale.base_value.abs() > 1e-12 { self.scale.base_value } else { 1.0 };
        match self.scale.mode {
            PriceScaleMode::Percentage => format!("{:.2}%", (price - base) / base * 100.0),
            PriceScaleMode::Indexed => format!("{:.2}", price / base * 100.0),
            _ => format!("{price:.p$}", p = self.precision),
        }
    }
}
