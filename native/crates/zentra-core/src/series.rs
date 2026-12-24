use crate::types::Ohlcv;

/// Result of calling [`BarSeries::update_bar`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BarUpdateAction {
    /// The bar was strictly newer than the last bar and appended.
    Appended,
    /// The bar matched the last bar's timestamp and replaced it in place.
    Updated,
    /// The bar was older than the last bar and ignored (or non-finite).
    Ignored,
}

/// Sorted, deduplicated ascending OHLCV bar storage.
#[derive(Debug, Clone, Default)]
pub struct BarSeries {
    bars: Vec<Ohlcv>,
}

impl BarSeries {
    pub fn new() -> Self {
        Self { bars: Vec::new() }
    }

    pub fn from_bars(bars: Vec<Ohlcv>) -> Self {
        let mut s = Self::new();
        s.set_bars(bars);
        s
    }

    /// Replaces all bars with a sorted, deduplicated slice (keeping the last occurrence per timestamp).
    pub fn set_bars(&mut self, mut bars: Vec<Ohlcv>) {
        bars.retain(is_valid_bar);
        bars.sort_by_key(|b| b.time_ms);
        // Deduplicate keeping the last bar for each timestamp.
        let mut deduped: Vec<Ohlcv> = Vec::with_capacity(bars.len());
        for bar in bars {
            if let Some(last) = deduped.last_mut()
                && last.time_ms == bar.time_ms
            {
                *last = bar;
            } else {
                deduped.push(bar);
            }
        }
        self.bars = deduped;
    }

    /// Applies a live streaming bar update.
    pub fn update_bar(&mut self, bar: Ohlcv) -> BarUpdateAction {
        if !is_valid_bar(&bar) {
            return BarUpdateAction::Ignored;
        }
        match self.bars.last_mut() {
            None => {
                self.bars.push(bar);
                BarUpdateAction::Appended
            }
            Some(last) if bar.time_ms > last.time_ms => {
                self.bars.push(bar);
                BarUpdateAction::Appended
            }
            Some(last) if bar.time_ms == last.time_ms => {
                *last = bar;
                BarUpdateAction::Updated
            }
            Some(_) => BarUpdateAction::Ignored,
        }
    }

    /// Prepends older historical bars, returning the count of newly inserted bars.
    pub fn prepend_bars(&mut self, mut older: Vec<Ohlcv>) -> usize {
        older.retain(is_valid_bar);
        if older.is_empty() {
            return 0;
        }
        older.sort_by_key(|b| b.time_ms);

        let cutoff = self.bars.first().map(|b| b.time_ms).unwrap_or(i64::MAX);
        let mut prefix: Vec<Ohlcv> = Vec::new();
        for bar in older {
            if bar.time_ms >= cutoff {
                continue;
            }
            if let Some(last) = prefix.last_mut()
                && last.time_ms == bar.time_ms
            {
                *last = bar;
            } else {
                prefix.push(bar);
            }
        }

        let added = prefix.len();
        if added > 0 {
            prefix.append(&mut self.bars);
            self.bars = prefix;
        }
        added
    }

    pub fn clear(&mut self) {
        self.bars.clear();
    }

    #[inline]
    pub fn bars(&self) -> &[Ohlcv] {
        &self.bars
    }

    #[inline]
    pub fn len(&self) -> usize {
        self.bars.len()
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.bars.is_empty()
    }

    #[inline]
    pub fn last(&self) -> Option<&Ohlcv> {
        self.bars.last()
    }

    #[inline]
    pub fn get(&self, index: usize) -> Option<&Ohlcv> {
        self.bars.get(index)
    }

    /// Binary searches for the bar with exact `time_ms`.
    #[inline]
    pub fn find_index_by_time(&self, time_ms: i64) -> Option<usize> {
        self.bars.binary_search_by_key(&time_ms, |b| b.time_ms).ok()
    }
}

#[inline]
fn is_valid_bar(bar: &Ohlcv) -> bool {
    bar.open.is_finite()
        && bar.high.is_finite()
        && bar.low.is_finite()
        && bar.close.is_finite()
        && bar.volume.is_finite()
}

/// Computes Heikin-Ashi candles from a standard OHLCV series.
pub fn compute_heikin_ashi(bars: &[Ohlcv]) -> Vec<Ohlcv> {
    let mut out = Vec::with_capacity(bars.len());
    let mut prev_open = 0.0_f64;
    let mut prev_close = 0.0_f64;

    for (i, b) in bars.iter().enumerate() {
        let ha_close = (b.open + b.high + b.low + b.close) * 0.25;
        let ha_open = if i == 0 {
            (b.open + b.close) * 0.5
        } else {
            (prev_open + prev_close) * 0.5
        };
        let ha_high = b.high.max(ha_open).max(ha_close);
        let ha_low = b.low.min(ha_open).min(ha_close);

        out.push(Ohlcv {
            time_ms: b.time_ms,
            open: ha_open,
            high: ha_high,
            low: ha_low,
            close: ha_close,
            volume: b.volume,
        });

        prev_open = ha_open;
        prev_close = ha_close;
    }

    out
}

/// Computes Renko bricks from a standard OHLCV series.
///
/// When `box_size` is `None` (or non-positive/non-finite), defaults to a 14-period ATR
/// with a 0.5% fallback of the first close price.
pub fn compute_renko(bars: &[Ohlcv], box_size: Option<f64>) -> Vec<Ohlcv> {
    let Some(first) = bars.first() else {
        return Vec::new();
    };
    if bars.len() < 2 {
        return Vec::new();
    }

    let resolved_box = box_size
        .filter(|v| v.is_finite() && *v > 1e-12)
        .unwrap_or_else(|| default_renko_box_size(bars, first.close));

    if !resolved_box.is_finite() || resolved_box <= 1e-12 {
        return Vec::new();
    }

    let mut bricks: Vec<Ohlcv> = Vec::new();
    let mut anchor = (first.close / resolved_box).round() * resolved_box;
    let mut direction: i8 = 0;
    const MAX_BRICKS: usize = 20_000;

    for b in &bars[1..] {
        let price = b.close;
        if !price.is_finite() {
            continue;
        }
        let mut diff = price - anchor;
        let threshold = if direction == 0 {
            resolved_box
        } else {
            resolved_box * 2.0
        };

        if direction >= 0 && diff >= resolved_box {
            let steps = (diff / resolved_box).floor() as usize;
            let count = steps.min(MAX_BRICKS.saturating_sub(bricks.len()));
            for _ in 0..count {
                let open = anchor;
                let close = anchor + resolved_box;
                bricks.push(Ohlcv {
                    time_ms: b.time_ms,
                    open,
                    high: close,
                    low: open,
                    close,
                    volume: b.volume,
                });
                anchor = close;
            }
            direction = 1;
        } else if direction == 1 && diff <= -threshold {
            // Reversal down starts one box below anchor.
            let mut open = anchor - resolved_box;
            diff = price - open;
            let steps = (-diff / resolved_box).floor() as usize;
            let count = steps.min(MAX_BRICKS.saturating_sub(bricks.len()));
            for _ in 0..count {
                let close = open - resolved_box;
                bricks.push(Ohlcv {
                    time_ms: b.time_ms,
                    open,
                    high: open,
                    low: close,
                    close,
                    volume: b.volume,
                });
                open = close;
                anchor = close;
            }
            direction = -1;
        } else if direction <= 0 && diff <= -resolved_box {
            let steps = (-diff / resolved_box).floor() as usize;
            let count = steps.min(MAX_BRICKS.saturating_sub(bricks.len()));
            for _ in 0..count {
                let open = anchor;
                let close = anchor - resolved_box;
                bricks.push(Ohlcv {
                    time_ms: b.time_ms,
                    open,
                    high: open,
                    low: close,
                    close,
                    volume: b.volume,
                });
                anchor = close;
            }
            direction = -1;
        } else if direction == -1 && diff >= threshold {
            // Reversal up starts one box above anchor.
            let mut open = anchor + resolved_box;
            diff = price - open;
            let steps = (diff / resolved_box).floor() as usize;
            let count = steps.min(MAX_BRICKS.saturating_sub(bricks.len()));
            for _ in 0..count {
                let close = open + resolved_box;
                bricks.push(Ohlcv {
                    time_ms: b.time_ms,
                    open,
                    high: close,
                    low: open,
                    close,
                    volume: b.volume,
                });
                open = close;
                anchor = close;
            }
            direction = 1;
        }

        if bricks.len() >= MAX_BRICKS {
            break;
        }
    }

    bricks
}

fn default_renko_box_size(bars: &[Ohlcv], fallback_price: f64) -> f64 {
    let period = 14usize;
    let mut sum_tr = 0.0_f64;
    let mut count = 0usize;
    for i in 1..bars.len().min(period + 1) {
        let cur = bars[i];
        let prev = bars[i - 1];
        let tr = (cur.high - cur.low)
            .max((cur.high - prev.close).abs())
            .max((cur.low - prev.close).abs());
        if tr.is_finite() {
            sum_tr += tr;
            count += 1;
        }
    }
    if count > 0 {
        let atr = sum_tr / count as f64;
        if atr > 1e-12 && atr.is_finite() {
            return atr;
        }
    }
    (fallback_price.abs() * 0.005).max(1e-6)
}
