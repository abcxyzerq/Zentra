//! The `ta` helpers a script computes with. Every helper returns a series as long as its bars.

use std::collections::VecDeque;

use zentra_core::Ohlcv;

/// One value per bar; `None` leaves a gap.
pub type Series = Vec<Option<f64>>;

/// A series or a single number standing for every bar.
#[derive(Clone, Copy)]
pub enum Src<'a> {
    Num(f64),
    Opt(&'a [Option<f64>]),
    Vals(&'a [f64]),
}

impl Src<'_> {
    /// The finite value at bar `i`.
    pub fn at(self, i: usize) -> Option<f64> {
        match self {
            Src::Num(v) => Some(v),
            Src::Opt(s) => s.get(i).copied().flatten(),
            Src::Vals(s) => s.get(i).copied(),
        }
        .filter(|v| v.is_finite())
    }
}

impl From<f64> for Src<'_> {
    fn from(v: f64) -> Self {
        Src::Num(v)
    }
}
impl<'a> From<&'a [Option<f64>]> for Src<'a> {
    fn from(v: &'a [Option<f64>]) -> Self {
        Src::Opt(v)
    }
}
impl<'a> From<&'a Series> for Src<'a> {
    fn from(v: &'a Series) -> Self {
        Src::Opt(v)
    }
}
impl<'a> From<&'a [f64]> for Src<'a> {
    fn from(v: &'a [f64]) -> Self {
        Src::Vals(v)
    }
}
impl<'a> From<&'a Vec<f64>> for Src<'a> {
    fn from(v: &'a Vec<f64>) -> Self {
        Src::Vals(v)
    }
}

fn length(n: f64) -> Result<usize, String> {
    let p = n.floor();
    if !p.is_finite() || p < 1.0 {
        return Err(format!("length must be a whole number of 1 or more, got {n}"));
    }
    Ok(p as usize)
}

#[derive(Clone, Copy)]
pub struct Ta<'a> {
    pub bars: &'a [Ohlcv],
}

impl Ta<'_> {
    fn each(&self, f: impl FnMut(usize) -> Option<f64>) -> Series {
        (0..self.bars.len()).map(f).collect()
    }

    pub fn sma<'x>(&self, x: impl Into<Src<'x>>, n: f64) -> Result<Series, String> {
        let (x, p) = (x.into(), length(n)?);
        let (mut sum, mut valid) = (0.0, 0usize);
        let resync = p.saturating_mul(4).max(1024);
        Ok(self.each(|i| {
            if let Some(v) = x.at(i) {
                sum += v;
                valid += 1;
            }
            if i >= p {
                if let Some(old) = x.at(i - p) {
                    sum -= old;
                    valid -= 1;
                }
                // Periodic resync keeps floating-point drift bounded on long series.
                if valid == p && i % resync == 0 {
                    sum = (i + 1 - p..=i).filter_map(|j| x.at(j)).sum();
                }
            }
            (i + 1 >= p && valid == p).then(|| sum / p as f64)
        }))
    }

    /// An exponential average with smoothing `k`, seeded by the first `p` values' mean.
    fn smoothed(&self, x: Src, p: usize, k: f64) -> Series {
        let mut prev = None;
        let (mut seed, mut seen) = (0.0, 0usize);
        self.each(|i| {
            if let Some(v) = x.at(i) {
                match prev {
                    Some(last) => prev = Some(v * k + last * (1.0 - k)),
                    None => {
                        seed += v;
                        seen += 1;
                        if seen == p {
                            prev = Some(seed / p as f64);
                        }
                    }
                }
            }
            prev
        })
    }

    pub fn ema<'x>(&self, x: impl Into<Src<'x>>, n: f64) -> Result<Series, String> {
        let p = length(n)?;
        Ok(self.smoothed(x.into(), p, 2.0 / (p as f64 + 1.0)))
    }

    pub fn rma<'x>(&self, x: impl Into<Src<'x>>, n: f64) -> Result<Series, String> {
        let p = length(n)?;
        Ok(self.smoothed(x.into(), p, 1.0 / p as f64))
    }

    pub fn wma<'x>(&self, x: impl Into<Src<'x>>, n: f64) -> Result<Series, String> {
        let (x, p) = (x.into(), length(n)?);
        let denom = p as f64 * (p as f64 + 1.0) / 2.0;
        Ok(self.each(|i| {
            if i + 1 < p {
                return None;
            }
            let mut sum = 0.0;
            for k in 0..p {
                sum += x.at(i + 1 - p + k)? * (k + 1) as f64;
            }
            Some(sum / denom)
        }))
    }

    pub fn stdev<'x>(&self, x: impl Into<Src<'x>>, n: f64) -> Result<Series, String> {
        let (x, p) = (x.into(), length(n)?);
        Ok(self.each(|i| {
            if i + 1 < p {
                return None;
            }
            let mut sum = 0.0;
            for j in i + 1 - p..=i {
                sum += x.at(j)?;
            }
            let mean = sum / p as f64;
            let mut sq = 0.0;
            for j in i + 1 - p..=i {
                let d = x.at(j)? - mean;
                sq += d * d;
            }
            Some((sq / p as f64).sqrt())
        }))
    }

    /// Sliding extremum in O(N) with a monotonic deque; `None` whenever any window value is.
    fn extremum(&self, x: Src, n: f64, max: bool) -> Result<Series, String> {
        let p = length(n)?;
        let mut queue: VecDeque<(usize, f64)> = VecDeque::new();
        let mut last_null = None;
        Ok(self.each(|i| {
            let Some(v) = x.at(i) else {
                last_null = Some(i);
                queue.clear();
                return None;
            };
            let start = (i + 1).saturating_sub(p);
            while queue.front().is_some_and(|&(j, _)| j < start) {
                queue.pop_front();
            }
            while queue.back().is_some_and(|&(_, back)| if max { back <= v } else { back >= v }) {
                queue.pop_back();
            }
            queue.push_back((i, v));
            if i + 1 < p || last_null.is_some_and(|j| j >= start) {
                return None;
            }
            queue.front().map(|&(_, v)| v)
        }))
    }

    pub fn highest<'x>(&self, x: impl Into<Src<'x>>, n: f64) -> Result<Series, String> {
        self.extremum(x.into(), n, true)
    }

    pub fn lowest<'x>(&self, x: impl Into<Src<'x>>, n: f64) -> Result<Series, String> {
        self.extremum(x.into(), n, false)
    }

    pub fn change<'x>(&self, x: impl Into<Src<'x>>, n: f64) -> Result<Series, String> {
        let (x, p) = (x.into(), length(n)?);
        Ok(self.each(|i| Some(x.at(i)? - x.at(i.checked_sub(p)?)?)))
    }

    pub fn rsi<'x>(&self, x: impl Into<Src<'x>>, n: f64) -> Result<Series, String> {
        let p = length(n)? as f64;
        let d = self.change(x, 1.0)?;
        let gains: Series = d.iter().map(|v| v.map(|v| v.max(0.0))).collect();
        let losses: Series = d.iter().map(|v| v.map(|v| (-v).max(0.0))).collect();
        let (gain, loss) = (self.rma(&gains, p)?, self.rma(&losses, p)?);
        Ok(self.each(|i| {
            let (g, l) = (gain[i]?, loss[i]?);
            Some(if l == 0.0 { 100.0 } else { 100.0 - 100.0 / (1.0 + g / l) })
        }))
    }

    pub fn tr(&self) -> Series {
        self.each(|i| {
            let b = &self.bars[i];
            let range = b.high - b.low;
            Some(match i.checked_sub(1).map(|j| self.bars[j].close) {
                Some(prev) => range.max((b.high - prev).abs()).max((b.low - prev).abs()),
                None => range,
            })
        })
    }

    pub fn atr(&self, n: f64) -> Result<Series, String> {
        self.rma(&self.tr(), n)
    }

    /// True on the bars where `a` rises above `b`.
    pub fn crossover<'a, 'b>(&self, a: impl Into<Src<'a>>, b: impl Into<Src<'b>>) -> Vec<bool> {
        crossed(self.bars.len(), a.into(), b.into())
    }

    /// True on the bars where `a` falls below `b`.
    pub fn crossunder<'a, 'b>(&self, a: impl Into<Src<'a>>, b: impl Into<Src<'b>>) -> Vec<bool> {
        crossed(self.bars.len(), b.into(), a.into())
    }
}

fn crossed(n: usize, a: Src, b: Src) -> Vec<bool> {
    (0..n)
        .map(|i| {
            let Some(j) = i.checked_sub(1) else { return false };
            matches!((a.at(j), b.at(j), a.at(i), b.at(i)), (Some(pa), Some(pb), Some(na), Some(nb)) if pa <= pb && na > nb)
        })
        .collect()
}
