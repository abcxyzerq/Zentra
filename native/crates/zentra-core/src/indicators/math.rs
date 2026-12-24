//! Series arithmetic of the built-in indicators. Every series has one value per bar, NaN where
//! there is none yet.

use crate::types::Ohlcv;

pub fn source(bars: &[Ohlcv], name: &str) -> Vec<f64> {
    let of: fn(&Ohlcv) -> f64 = match name.to_ascii_lowercase().as_str() {
        "open" => |b| b.open,
        "high" => |b| b.high,
        "low" => |b| b.low,
        "hl2" => |b| (b.high + b.low) / 2.0,
        "hlc3" => |b| (b.high + b.low + b.close) / 3.0,
        "ohlc4" => |b| (b.open + b.high + b.low + b.close) / 4.0,
        "hlcc4" => |b| (b.high + b.low + b.close + b.close) / 4.0,
        _ => |b| b.close,
    };
    bars.iter().map(of).collect()
}

/// `f` of the finite values.
pub fn map(v: &[f64], f: impl Fn(f64) -> f64) -> Vec<f64> {
    v.iter().map(|&x| if x.is_finite() { f(x) } else { f64::NAN }).collect()
}

/// `f` where both have a value.
pub fn zip(a: &[f64], b: &[f64], f: impl Fn(f64, f64) -> f64) -> Vec<f64> {
    a.iter().zip(b).map(|(&x, &y)| if x.is_finite() && y.is_finite() { f(x, y) } else { f64::NAN }).collect()
}

pub fn sub(a: &[f64], b: &[f64]) -> Vec<f64> {
    zip(a, b, |x, y| x - y)
}

/// `f` of every full window. A gap in the series starts the count again.
fn windowed(v: &[f64], len: usize, f: impl Fn(&[f64]) -> f64) -> Vec<f64> {
    let mut run = 0;
    (0..v.len())
        .map(|i| {
            run = if v[i].is_finite() { run + 1 } else { 0 };
            if len > 0 && run >= len { f(&v[i + 1 - len..=i]) } else { f64::NAN }
        })
        .collect()
}

fn total(w: &[f64]) -> f64 {
    w.iter().fold(0.0, |s, x| s + x)
}

pub fn sum(v: &[f64], len: usize) -> Vec<f64> {
    windowed(v, len, total)
}

pub fn sma(v: &[f64], len: usize) -> Vec<f64> {
    windowed(v, len, |w| total(w) / len as f64)
}

pub fn wma(v: &[f64], len: usize) -> Vec<f64> {
    let norm = (len * (len + 1)) as f64 / 2.0;
    windowed(v, len, |w| w.iter().enumerate().fold(0.0, |s, (k, x)| s + x * (k + 1) as f64) / norm)
}

pub fn vwma(v: &[f64], volume: &[f64], len: usize) -> Vec<f64> {
    let priced = zip(v, volume, |p, q| p * q);
    zip(&sum(&priced, len), &sum(volume, len), |a, b| if b > 0.0 { a / b } else { f64::NAN })
}

pub fn stdev(v: &[f64], len: usize) -> Vec<f64> {
    windowed(v, len, |w| {
        let mean = total(w) / len as f64;
        (w.iter().fold(0.0, |s, x| s + (x - mean) * (x - mean)) / len as f64).sqrt()
    })
}

/// Mean distance from the mean.
pub fn mean_dev(v: &[f64], len: usize) -> Vec<f64> {
    windowed(v, len, |w| {
        let mean = total(w) / len as f64;
        w.iter().fold(0.0, |s, x| s + (x - mean).abs()) / len as f64
    })
}

pub fn highest(v: &[f64], len: usize) -> Vec<f64> {
    windowed(v, len, |w| w.iter().copied().fold(f64::NEG_INFINITY, f64::max))
}

pub fn lowest(v: &[f64], len: usize) -> Vec<f64> {
    windowed(v, len, |w| w.iter().copied().fold(f64::INFINITY, f64::min))
}

/// Bars since the window's extreme, the newest of equal ones: `better(x, best)` takes `x`.
pub fn bars_since(v: &[f64], len: usize, better: impl Fn(f64, f64) -> bool) -> Vec<f64> {
    windowed(v, len, |w| {
        let at = (1..w.len()).fold(0, |at, k| if better(w[k], w[at]) { k } else { at });
        (w.len() - 1 - at) as f64
    })
}

/// Starts at the mean of the first `len` values, then moves by `alpha` toward each new one.
fn recursive(v: &[f64], len: usize, alpha: f64) -> Vec<f64> {
    let (mut run, mut prev) = (0, f64::NAN);
    (0..v.len())
        .map(|i| {
            let x = v[i];
            if !x.is_finite() {
                (run, prev) = (0, f64::NAN);
                return f64::NAN;
            }
            run += 1;
            if prev.is_finite() {
                prev = alpha * x + (1.0 - alpha) * prev;
            } else if len > 0 && run >= len {
                prev = total(&v[i + 1 - len..=i]) / len as f64;
            }
            prev
        })
        .collect()
}

pub fn ema(v: &[f64], len: usize) -> Vec<f64> {
    recursive(v, len, 2.0 / (len as f64 + 1.0))
}

pub fn rma(v: &[f64], len: usize) -> Vec<f64> {
    recursive(v, len, 1.0 / len as f64)
}

/// `f(now, then)` with the value `n` bars back.
fn back(v: &[f64], n: usize, f: impl Fn(f64, f64) -> f64) -> Vec<f64> {
    (0..v.len()).map(|i| if i >= n && v[i].is_finite() && v[i - n].is_finite() { f(v[i], v[i - n]) } else { f64::NAN }).collect()
}

pub fn change(v: &[f64], n: usize) -> Vec<f64> {
    back(v, n, |a, b| a - b)
}

pub fn roc(v: &[f64], n: usize) -> Vec<f64> {
    back(v, n, |a, b| if b != 0.0 { (100.0 * (a - b)) / b } else { f64::NAN })
}

/// The series moved `n` bars to the right (to the left when negative).
pub fn shift(v: &[f64], n: i64) -> Vec<f64> {
    (0..v.len() as i64).map(|i| usize::try_from(i - n).ok().and_then(|j| v.get(j)).copied().unwrap_or(f64::NAN)).collect()
}

pub fn true_range(bars: &[Ohlcv]) -> Vec<f64> {
    (0..bars.len())
        .map(|i| {
            let b = &bars[i];
            let range = b.high - b.low;
            let Some(before) = i.checked_sub(1).map(|p| bars[p].close) else { return range };
            range.max((b.high - before).abs()).max((b.low - before).abs())
        })
        .collect()
}

pub fn atr(bars: &[Ohlcv], len: usize) -> Vec<f64> {
    rma(&true_range(bars), len)
}

pub fn rsi(v: &[f64], len: usize) -> Vec<f64> {
    let d = change(v, 1);
    let (up, down) = (map(&d, |x| x.max(0.0)), map(&d, |x| (-x).max(0.0)));
    zip(&rma(&up, len), &rma(&down, len), |u, w| if w == 0.0 { 100.0 } else { 100.0 - 100.0 / (1.0 + u / w) })
}

pub fn stoch(v: &[f64], high: &[f64], low: &[f64], len: usize) -> Vec<f64> {
    let (hh, ll) = (highest(high, len), lowest(low, len));
    let range = zip(&hh, &ll, |h, l| h - l);
    zip(&zip(v, &ll, |x, l| 100.0 * (x - l)), &range, |x, r| if r == 0.0 { 50.0 } else { x / r })
}

/// The least-squares line of the last `len` values, `offset` bars before its end.
pub fn linreg(v: &[f64], len: usize, offset: f64) -> Vec<f64> {
    let n = len as f64;
    let sx = ((n - 1.0) * n) / 2.0;
    let sxx = ((n - 1.0) * n * (2.0 * n - 1.0)) / 6.0;
    let denom = n * sxx - sx * sx;
    windowed(v, len, |w| {
        let (sy, sxy) = w.iter().enumerate().fold((0.0, 0.0), |(sy, sxy), (x, y)| (sy + y, sxy + x as f64 * y));
        let slope = if denom == 0.0 { 0.0 } else { (n * sxy - sx * sy) / denom };
        (sy - slope * sx) / n + slope * (n - 1.0 - offset)
    })
}

pub fn hma(v: &[f64], len: usize) -> Vec<f64> {
    let n = len.max(2);
    let raw = sub(&map(&wma(v, n / 2), |x| 2.0 * x), &wma(v, n));
    wma(&raw, ((n as f64).sqrt().round() as usize).max(1))
}

/// Mean of each window by `weights`, the oldest bar's first.
fn weighted(v: &[f64], weights: &[f64]) -> Vec<f64> {
    let norm = total(weights);
    windowed(v, weights.len(), |w| w.iter().zip(weights).fold(0.0, |s, (x, k)| s + x * k) / norm)
}

pub fn alma(v: &[f64], len: usize, offset: f64, sigma: f64) -> Vec<f64> {
    let (m, s) = (offset * (len as f64 - 1.0), len as f64 / sigma.max(1e-9));
    let weights: Vec<f64> = (0..len).map(|i| (-(i as f64 - m).powi(2) / (2.0 * s * s)).exp()).collect();
    weighted(v, &weights)
}

pub fn hamming(v: &[f64], len: usize) -> Vec<f64> {
    if len <= 1 {
        return map(v, |x| x);
    }
    let weights: Vec<f64> = (0..len).map(|i| 0.54 - 0.46 * ((2.0 * std::f64::consts::PI * (len - 1 - i) as f64) / (len as f64 - 1.0)).cos()).collect();
    weighted(v, &weights)
}

pub fn dema(v: &[f64], len: usize) -> Vec<f64> {
    let first = ema(v, len);
    sub(&map(&first, |x| 2.0 * x), &ema(&first, len))
}

pub fn tema(v: &[f64], len: usize) -> Vec<f64> {
    let first = ema(v, len);
    let second = ema(&first, len);
    let third = ema(&second, len);
    zip(&zip(&first, &second, |a, b| 3.0 * a - 3.0 * b), &third, |a, b| a + b)
}

pub fn kama(v: &[f64], len: usize) -> Vec<f64> {
    let (fast, slow) = (2.0 / 3.0, 2.0 / 31.0);
    let direction = map(&change(v, len), f64::abs);
    let noise = sum(&map(&change(v, 1), f64::abs), len);
    let mut prev = f64::NAN;
    (0..v.len())
        .map(|i| {
            let (x, d, w) = (v[i], direction[i], noise[i]);
            if !x.is_finite() {
                return f64::NAN;
            }
            if !prev.is_finite() {
                prev = x;
            } else if d.is_finite() && w.is_finite() {
                let er = if w == 0.0 { 0.0 } else { d / w };
                prev += (er * (fast - slow) + slow).powi(2) * (x - prev);
            }
            prev
        })
        .collect()
}

pub fn mcginley(v: &[f64], len: usize) -> Vec<f64> {
    let mut prev = f64::NAN;
    v.iter()
        .map(|&x| {
            if !x.is_finite() {
                return f64::NAN;
            }
            if prev.is_finite() {
                let ratio: f64 = if prev == 0.0 { 0.0 } else { x / prev };
                let denom = len as f64 * ratio.powi(4);
                prev += if denom == 0.0 { 0.0 } else { (x - prev) / denom };
            } else {
                prev = x;
            }
            prev
        })
        .collect()
}

pub fn cmo(v: &[f64], len: usize) -> Vec<f64> {
    let d = change(v, 1);
    let (up, down) = (sum(&map(&d, |x| x.max(0.0)), len), sum(&map(&d, |x| (-x).max(0.0)), len));
    zip(&up, &down, |u, w| if u + w == 0.0 { 0.0 } else { (100.0 * (u - w)) / (u + w) })
}

/// Four bars weighted 1, 2, 2, 1.
pub fn swma(v: &[f64]) -> Vec<f64> {
    windowed(v, 4, |w| (w[0] + 2.0 * w[1] + 2.0 * w[2] + w[3]) / 6.0)
}

/// Share of the `len` values before each bar that are not above it.
pub fn percent_rank(v: &[f64], len: usize) -> Vec<f64> {
    windowed(v, len + 1, |w| (100 * w[..len].iter().filter(|&&y| y <= w[len]).count()) as f64 / len as f64)
}

/// Running total; a gap adds nothing.
pub fn cum_sum(v: &[f64]) -> Vec<f64> {
    let mut acc = f64::NAN;
    v.iter()
        .map(|&x| {
            if x.is_finite() {
                acc = if acc.is_nan() { x } else { acc + x };
            }
            acc
        })
        .collect()
}
