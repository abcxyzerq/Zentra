//! What each built-in indicator plots. `catalog.json` has their names and inputs.

use std::collections::HashMap;

use super::ink::{self, BULLISH, NEUTRAL, blend, faded};
use super::math::*;
use crate::types::{BandFill, HLine, IndicatorOutput, InputSchema, InputValue, LineStyle, Ohlcv, OverlayLine, PlotSeries, PlotStyle, Rgba, Wash};

const DAY: i64 = 86_400_000;

/// Bars and inputs of one run; an input that is not set has the catalog's value.
pub struct Ctx<'a> {
    pub bars: &'a [Ohlcv],
    pub inputs: &'a HashMap<String, InputValue>,
    pub schema: &'a [InputSchema],
}

impl Ctx<'_> {
    fn get<T>(&self, key: &str, read: impl Fn(&InputValue) -> Option<T>) -> Option<T> {
        self.inputs.get(key).and_then(&read).or_else(|| self.schema.iter().find(|s| s.key == key).and_then(|s| read(&s.default)))
    }

    fn num(&self, key: &str) -> f64 {
        let read = |v: &InputValue| match v {
            InputValue::Int(v) => Some(*v as f64),
            InputValue::Float(v) => Some(*v).filter(|v| v.is_finite()),
            _ => None,
        };
        self.get(key, read).unwrap_or(0.0)
    }

    fn len(&self, key: &str) -> usize {
        self.num(key).max(0.0) as usize
    }

    fn on(&self, key: &str) -> bool {
        self.get(key, |v| if let InputValue::Bool(v) = v { Some(*v) } else { None }).unwrap_or(false)
    }

    fn text(&self, key: &str) -> String {
        self.get(key, |v| v.as_str().filter(|s| !s.is_empty()).map(String::from)).unwrap_or_default()
    }

    fn ink(&self, key: &str) -> Rgba {
        self.get(key, |v| v.as_str().and_then(ink::parse)).unwrap_or(NEUTRAL)
    }

    fn src(&self) -> Vec<f64> {
        source(self.bars, &self.text("source"))
    }

    fn of(&self, f: impl Fn(&Ohlcv) -> f64) -> Vec<f64> {
        self.bars.iter().map(f).collect()
    }

    fn close(&self) -> Vec<f64> {
        self.of(|b| b.close)
    }

    fn high(&self) -> Vec<f64> {
        self.of(|b| b.high)
    }

    fn low(&self) -> Vec<f64> {
        self.of(|b| b.low)
    }

    fn volume(&self) -> Vec<f64> {
        self.of(|b| b.volume)
    }

    fn atr(&self, len: usize) -> Vec<f64> {
        atr(self.bars, len)
    }

    fn average(&self, kind: &str, v: &[f64], len: usize) -> Vec<f64> {
        match kind {
            "EMA" => ema(v, len),
            "WMA" => wma(v, len),
            "RMA" | "RMA (SMMA)" | "SMMA (Wilder)" | "Wilder (RMA)" => rma(v, len),
            "HMA" => hma(v, len),
            "ALMA" => alma(v, len, self.num("almaOffset"), self.num("almaSigma")),
            "VWMA" => vwma(v, &self.volume(), len),
            "DEMA" => dema(v, len),
            "TEMA" => tema(v, len),
            "KAMA" => kama(v, len),
            "LSMA" => linreg(v, len, self.num("lsmaOffset").trunc()),
            "McGinley" => mcginley(v, len),
            "Hamming" => hamming(v, len),
            _ => sma(v, len),
        }
    }
}

// Pieces of an output

type Inks = Vec<Option<Rgba>>;

/// One colour per bar with a value.
fn inks(v: &[f64], f: impl Fn(usize, f64) -> Rgba) -> Inks {
    v.iter().enumerate().map(|(i, &x)| x.is_finite().then(|| f(i, x))).collect()
}

/// The value before each bar, else the bar's own.
fn before(v: &[f64], i: usize) -> f64 {
    i.checked_sub(1).map(|p| v[p]).filter(|p| p.is_finite()).unwrap_or(v[i])
}

fn plot(id: &str, title: &str, values: Vec<f64>, color: Rgba) -> PlotSeries {
    let values = values.into_iter().map(|v| Some(v).filter(|v| v.is_finite())).collect();
    PlotSeries { line_width: 1.0, ..PlotSeries::line(id, title, ink::hex(color), values) }
}

impl PlotSeries {
    fn wide(mut self, width: f32) -> Self {
        self.line_width = width;
        self
    }

    fn inked(mut self, colors: Inks) -> Self {
        self.colors = Some(colors);
        self
    }

    fn drawn(mut self, style: PlotStyle) -> Self {
        self.style = style;
        self
    }
}

/// A level that only fills are drawn to. It keeps the level in view too.
fn anchor(id: &str, bars: usize, level: f64) -> PlotSeries {
    PlotSeries { pane: false, legend: false, ..plot(id, id, vec![level; bars], [0; 4]) }
}

fn band(id: &str, from: &str, to: &str, color: Rgba) -> BandFill {
    BandFill { id: id.into(), upper_plot_id: from.into(), lower_plot_id: to.into(), color: ink::hex(color), colors: None, gradient: None }
}

fn washed(id: &str, from: &str, to: &str, gradient: Vec<Option<Wash>>) -> BandFill {
    BandFill { gradient: Some(gradient), ..band(id, from, to, faded(NEUTRAL, 100.0)) }
}

fn level(id: &str, price: f64, color: Rgba, style: LineStyle) -> HLine {
    HLine { id: id.into(), price, color: ink::hex(color), style, label: None }
}

use LineStyle::{Dashed, Dotted, Solid};

/// From strong at the value to nothing at the base.
fn wash(v: &[f64], base: f64, value_fade: f64, ink: impl Fn(usize, f64) -> Rgba) -> Vec<Option<Wash>> {
    let one = |(i, &x): (usize, &f64)| {
        let ink = ink(i, x);
        let (strong, clear) = (faded(ink, value_fade), faded(ink, 100.0));
        let (top_color, bottom_color) = if x > base { (strong, clear) } else { (clear, strong) };
        x.is_finite().then(|| Wash { top: x.max(base), bottom: x.min(base), top_color, bottom_color })
    };
    v.iter().enumerate().map(one).collect()
}

/// Rising, falling, or level with the bar before.
fn slope_inks(v: &[f64], [up, down, flat]: [Rgba; 3]) -> Inks {
    inks(v, |i, x| side(x, if i == 0 { f64::NAN } else { v[i - 1] }, [up, down, flat]))
}

fn side(x: f64, than: f64, [above, below, level]: [Rgba; 3]) -> Rgba {
    if x > than {
        above
    } else if x < than {
        below
    } else {
        level
    }
}

fn slope_line(c: &Ctx, id: &str, title: &str, values: Vec<f64>) -> IndicatorOutput {
    let flat = c.ink("neutralColor");
    let tints = c.on("trendColor").then(|| slope_inks(&values, [c.ink("bullColor"), c.ink("bearColor"), flat]));
    let line = PlotSeries { colors: tints, ..plot(id, title, values, flat).wide(c.num("lineWidth") as f32) };
    plots(vec![line])
}

fn plots(plots: Vec<PlotSeries>) -> IndicatorOutput {
    IndicatorOutput { plots, ..Default::default() }
}

/// A middle line on the side of the price between two bands, red above down to green below.
fn channel(c: &Ctx, id: &str, basis: Vec<f64>, upper: Vec<f64>, lower: Vec<f64>) -> IndicatorOutput {
    let (bull, bear, flat) = (c.ink("bullColor"), c.ink("bearColor"), c.ink("basisColor"));
    let tints = inks(&basis, |i, b| side(c.bars[i].close, b, [bull, bear, flat]));
    let fill = upper.iter().zip(&lower).map(|(&top, &bottom)| {
        (top.is_finite() && bottom.is_finite()).then(|| Wash { top, bottom, top_color: faded(bear, 90.0), bottom_color: faded(bull, 90.0) })
    });
    let gradient = fill.collect();
    IndicatorOutput {
        plots: vec![
            plot("basis", "Basis", basis, flat).inked(tints),
            plot("upper", "Upper", upper, faded(bear, 30.0)),
            plot("lower", "Lower", lower, faded(bull, 30.0)),
        ],
        bands: vec![washed(id, "upper", "lower", gradient)],
        ..Default::default()
    }
}

/// Shades beyond the two levels, out to the ends of the scale.
fn zones(out: &mut IndicatorOutput, bars: usize, [high, low]: [f64; 2], [top, bottom]: [f64; 2], [high_ink, low_ink]: [Rgba; 2], fade: f64) {
    out.plots.extend([anchor("obAnchor", bars, high), anchor("osAnchor", bars, low), anchor("topAnchor", bars, top), anchor("bottomAnchor", bars, bottom)]);
    out.bands.extend([band("obZone", "obAnchor", "topAnchor", faded(high_ink, fade)), band("osZone", "osAnchor", "bottomAnchor", faded(low_ink, fade))]);
}

/// A line that goes from one colour to another between two levels of a scale with ends.
struct Bounded {
    id: &'static str,
    title: &'static str,
    ends: [f64; 2],
    /// Upper and lower.
    levels: [f64; 2],
    /// At the lower level, in the middle, at the upper one.
    inks: [Rgba; 3],
    level_ink: Rgba,
    width: f32,
    fade: f64,
    middle: Option<f64>,
    fill: Option<Rgba>,
    wash: bool,
}

impl Bounded {
    fn new(id: &'static str, title: &'static str, ends: [f64; 2], levels: [f64; 2], inks: [Rgba; 3], level_ink: Rgba) -> Self {
        Bounded { id, title, ends, levels, inks, level_ink, width: 1.0, fade: 92.0, middle: None, fill: None, wash: false }
    }

    fn out(self, values: Vec<f64>) -> IndicatorOutput {
        let [high, low] = self.levels;
        let mid = (high + low) / 2.0;
        let bars = values.len();
        let tint = |_, x| ink::ramp(x, [low, mid, high], self.inks);
        let washing = self.wash.then(|| wash(&values, mid, 50.0, tint));
        let mut out = plots(vec![plot(self.id, self.title, values.clone(), self.inks[1]).wide(self.width).inked(inks(&values, tint))]);
        zones(&mut out, bars, self.levels, self.ends, [self.inks[2], self.inks[0]], self.fade);
        out.bands.extend(self.fill.map(|c| band("band", "obAnchor", "osAnchor", c)));
        if let Some(gradient) = washing {
            out.plots.push(anchor("midAnchor", bars, mid));
            out.bands.push(washed("wash", self.id, "midAnchor", gradient));
        }
        out.hlines.push(level("overbought", high, self.level_ink, Dashed));
        out.hlines.extend(self.middle.map(|m| level("midline", m, self.level_ink, Dotted)));
        out.hlines.push(level("oversold", low, self.level_ink, Dashed));
        out
    }
}

/// A line around zero, coloured by its side and washed toward it.
struct Centered {
    id: &'static str,
    title: &'static str,
    /// Above, below, on it.
    inks: [Rgba; 3],
    zero_ink: Rgba,
    zero_style: LineStyle,
    width: f32,
    fill: bool,
    fade: f64,
    extra: Vec<PlotSeries>,
    levels: Vec<HLine>,
}

impl Centered {
    fn new(id: &'static str, title: &'static str, inks: [Rgba; 3], zero_ink: Rgba) -> Self {
        Centered { id, title, inks, zero_ink, zero_style: Dashed, width: 1.0, fill: true, fade: 50.0, extra: Vec::new(), levels: Vec::new() }
    }

    fn out(self, values: Vec<f64>) -> IndicatorOutput {
        let bars = values.len();
        let tint = |_, x| side(x, 0.0, self.inks);
        let mut out = plots(vec![plot(self.id, self.title, values.clone(), self.inks[2]).wide(self.width).inked(inks(&values, tint))]);
        out.plots.extend(self.extra);
        if self.fill {
            out.plots.push(anchor("baseline", bars, 0.0));
            out.bands.push(washed("wash", self.id, "baseline", wash(&values, 0.0, self.fade, tint)));
        }
        out.hlines = vec![level("zero", 0.0, self.zero_ink, self.zero_style)];
        out.hlines.extend(self.levels);
        out
    }
}

fn columns(id: &str, title: &str, values: Vec<f64>, color: Rgba) -> PlotSeries {
    plot(id, title, values, color).drawn(PlotStyle::Columns)
}

fn trio(c: &Ctx) -> [Rgba; 3] {
    [c.ink("bullColor"), c.ink("bearColor"), c.ink("color")]
}

// Averages

fn fixed_average(c: &Ctx, id: &str, title: &str, f: fn(&[f64], usize) -> Vec<f64>) -> IndicatorOutput {
    let values = shift(&f(&c.src(), c.len("length")), c.num("offset") as i64);
    plots(vec![plot(id, title, values, c.ink("color")).wide(2.0)])
}

fn moving_average(c: &Ctx) -> IndicatorOutput {
    let one = |kind: &str, src: &str, len: &str| shift(&c.average(kind, &source(c.bars, &c.text(src)), c.len(len)), c.num("offset") as i64);
    let kind = c.text("maType");
    let mut out = plots(vec![plot("ma", &kind, one(&kind, "source", "length"), c.ink("color")).wide(2.0)]);
    if c.on("showMa2") {
        let kind = c.text("ma2Type");
        out.plots.push(plot("ma2", &format!("{kind} 2"), one(&kind, "ma2Source", "ma2Length"), c.ink("ma2Color")).wide(2.0));
    }
    out
}

fn zlema(c: &Ctx) -> IndicatorOutput {
    let (len, src) = (c.len("length"), c.src());
    let lag = ((len as f64 - 1.0) / 2.0).round() as i64;
    slope_line(c, "zlema", "ZLEMA", ema(&zip(&src, &shift(&src, lag), |a, b| 2.0 * a - b), len))
}

fn vidya(c: &Ctx) -> IndicatorOutput {
    let (src, len) = (c.src(), c.len("scalerLength"));
    let scale = if c.text("scaler").starts_with("Volatility") {
        zip(&stdev(&src, len), &stdev(&src, c.len("refLength")), |s, r| if r > 0.0 { s / r } else { 0.0 })
    } else {
        map(&cmo(&src, len), |x| x.abs() / 100.0)
    };
    let base = 2.0 / (c.num("length") + 1.0);
    let mut prev = f64::NAN;
    let step = |(&x, &k): (&f64, &f64)| {
        if x.is_finite() {
            let alpha = (base * k).min(1.0);
            prev = if prev.is_finite() && k.is_finite() { alpha * x + (1.0 - alpha) * prev } else { x };
        }
        if x.is_finite() { prev } else { x }
    };
    let values: Vec<f64> = src.iter().zip(&scale).map(step).collect();
    let width = c.num("lineWidth") as f32;
    if !c.on("trendColor") {
        return plots(vec![plot("vidya", "VIDYA", values, c.ink("neutralColor")).wide(width)]);
    }
    let (bull, bear, flat) = (c.ink("bullColor"), c.ink("bearColor"), c.ink("flatColor"));
    let (threshold, range, fade) = (c.num("flatThreshold"), c.atr(c.len("atrLength")), c.on("adaptiveGradient"));
    let tints = inks(&values, |i, x| {
        let slope = x - before(&values, i);
        let normal = if range[i].is_finite() && range[i] != 0.0 { slope / range[i] } else { 0.0 };
        let ink = if normal > threshold {
            bull
        } else if normal < -threshold {
            bear
        } else {
            return flat;
        };
        if fade { blend(scale[i].min(1.0), 0.0, 1.0, flat, ink) } else { ink }
    });
    plots(vec![plot("vidya", "VIDYA", values, flat).wide(width).inked(tints)])
}

fn envelope(c: &Ctx) -> IndicatorOutput {
    let basis = c.average(&c.text("maType"), &c.src(), c.len("length"));
    let k = c.num("percent") / 100.0;
    let (upper, lower) = (map(&basis, |x| x * (1.0 + k)), map(&basis, |x| x * (1.0 - k)));
    channel(c, "envelope", basis, upper, lower)
}

fn regression_slope(c: &Ctx) -> IndicatorOutput {
    let (len, src) = (c.len("length"), c.src());
    let values = sub(&linreg(&src, len, 0.0), &linreg(&src, len, 1.0));
    let ink = [c.ink("bullColor"), c.ink("bearColor"), c.ink("lineColor")];
    let tints = inks(&values, |_, s| side(s, 0.0, ink));
    let line = plot("slope", "Slope", values, ink[2]).wide(2.0).inked(tints);
    IndicatorOutput { hlines: vec![level("zero", 0.0, faded(NEUTRAL, 50.0), Dashed)], ..plots(vec![line]) }
}

// Bands and stops

fn bollinger(c: &Ctx) -> [Vec<f64>; 4] {
    let (len, mult, src) = (c.len("length"), c.num("mult"), c.src());
    let basis = sma(&src, len);
    let dev = map(&stdev(&src, len), |x| x * mult);
    let (upper, lower) = (zip(&basis, &dev, |b, d| b + d), zip(&basis, &dev, |b, d| b - d));
    [src, basis, upper, lower]
}

fn bollinger_bands(c: &Ctx) -> IndicatorOutput {
    let [_, basis, upper, lower] = bollinger(c);
    let ink = c.ink("color");
    IndicatorOutput {
        bands: vec![band("bb", "upper", "lower", c.ink("fillColor"))],
        ..plots(vec![plot("basis", "Basis", basis, c.ink("basisColor")), plot("upper", "Upper", upper, ink), plot("lower", "Lower", lower, ink)])
    }
}

fn percent_b(c: &Ctx) -> IndicatorOutput {
    let [src, _, upper, lower] = bollinger(c);
    let range = zip(&upper, &lower, |u, l| if u == l { f64::NAN } else { u - l });
    let values = zip(&zip(&src, &lower, |x, l| x - l), &range, |a, b| a / b);
    let (bull, bear, levels) = (c.ink("bullColor"), c.ink("bearColor"), c.ink("levelsColor"));
    let tint = |_, x| if x > 0.5 { bull } else { bear };
    let mid = PlotSeries { pane: false, legend: false, ..plot("mid", "Midline", map(&values, |_| 0.5), levels) };
    let bands = if c.on("gradientFill") { vec![washed("pbFill", "pb", "mid", wash(&values, 0.5, 50.0, tint))] } else { Vec::new() };
    let tints = inks(&values, tint);
    IndicatorOutput {
        plots: vec![plot("pb", "%B", values, bear).inked(tints), mid],
        bands,
        hlines: vec![
            level("overbought", c.num("overbought"), levels, Dashed),
            level("oversold", c.num("oversold"), levels, Dashed),
            level("midline", 0.5, faded(levels, 50.0), Dotted),
        ],
        ..Default::default()
    }
}

fn bandwidth(c: &Ctx) -> IndicatorOutput {
    let [_, basis, upper, lower] = bollinger(c);
    let values = zip(&sub(&upper, &lower), &basis, |w, b| if b == 0.0 { f64::NAN } else { w / b });
    let (squeeze, bulge) = (lowest(&values, c.len("lookback")), highest(&values, c.len("lookback")));
    let (base, squeeze_ink, bulge_ink) = (c.ink("color"), c.ink("squeezeColor"), c.ink("bulgeColor"));
    let tint = |i: usize, x| {
        if x <= squeeze[i] {
            squeeze_ink
        } else if x >= bulge[i] {
            bulge_ink
        } else {
            base
        }
    };
    let gradient = values.iter().enumerate().map(|(i, &x)| {
        let ink = tint(i, x);
        x.is_finite().then(|| Wash { top: x, bottom: 0.0, top_color: faded(ink, 50.0), bottom_color: faded(ink, 100.0) })
    });
    let bands = if c.on("gradientFill") { vec![washed("bbwFill", "bbw", "zero", gradient.collect())] } else { Vec::new() };
    let mut out = plots(vec![
        plot("bbw", "BandWidth", values.clone(), base).inked(inks(&values, tint)),
        plot("zero", "Zero Line", map(&values, |_| 0.0), faded(NEUTRAL, 90.0)),
    ]);
    if c.on("showSqueeze") {
        out.plots.push(plot("squeeze", "Squeeze Level", squeeze, squeeze_ink));
    }
    if c.on("showBulge") {
        out.plots.push(plot("bulge", "Bulge Level", bulge, bulge_ink));
    }
    IndicatorOutput { bands, ..out }
}

fn keltner(c: &Ctx) -> IndicatorOutput {
    let basis = ema(&c.src(), c.len("length"));
    let mult = c.num("mult");
    let range = map(&c.atr(c.len("atrLength")), |x| x * mult);
    let (upper, lower) = (zip(&basis, &range, |b, r| b + r), zip(&basis, &range, |b, r| b - r));
    channel(c, "kc", basis, upper, lower)
}

fn donchian(c: &Ctx) -> IndicatorOutput {
    let len = c.len("length");
    let (upper, lower) = (highest(&c.high(), len), lowest(&c.low(), len));
    let middle = zip(&upper, &lower, |u, l| (u + l) / 2.0);
    IndicatorOutput {
        bands: vec![band("dc", "upper", "lower", c.ink("fillColor"))],
        ..plots(vec![
            plot("upper", "Upper", upper, c.ink("upperColor")),
            plot("middle", "Middle", middle, c.ink("middleColor")).drawn(PlotStyle::Circles),
            plot("lower", "Lower", lower, c.ink("lowerColor")),
        ])
    }
}

/// A stop `mult` ranges below the highest high and one as far above the lowest low.
fn stops(c: &Ctx, len: usize, mult: f64) -> (Vec<f64>, Vec<f64>) {
    let range = map(&c.atr(len), |x| x * mult);
    (zip(&highest(&c.high(), len), &range, |h, r| h - r), zip(&lowest(&c.low(), len), &range, |l, r| l + r))
}

fn chandelier(c: &Ctx) -> IndicatorOutput {
    let (mut long, mut short) = stops(c, c.len("length"), c.num("mult"));
    if c.on("ratchet") {
        for i in 1..c.bars.len() {
            let close = c.bars[i - 1].close;
            let (last_long, last_short) = (before(&long, i), before(&short, i));
            if long[i].is_finite() && close > last_long {
                long[i] = long[i].max(last_long);
            }
            if short[i].is_finite() && close < last_short {
                short[i] = short[i].min(last_short);
            }
        }
    }
    plots(vec![plot("long", "Long Stop", long, c.ink("longColor")), plot("short", "Short Stop", short, c.ink("shortColor"))])
}

fn chande_kroll(c: &Ctx) -> IndicatorOutput {
    let (high, low) = stops(c, c.len("p"), c.num("x"));
    let q = c.len("q");
    plots(vec![
        plot("stopShort", "Short Stop", highest(&high, q), c.ink("shortColor")),
        plot("stopLong", "Long Stop", lowest(&low, q), c.ink("longColor")),
    ])
}

fn supertrend(c: &Ctx) -> IndicatorOutput {
    let (mult, range) = (c.num("mult"), c.atr(c.len("atrLength")));
    let mut up = vec![f64::NAN; c.bars.len()];
    let mut down = up.clone();
    let (mut upper, mut lower, mut rising) = (f64::NAN, f64::NAN, false);
    for (i, b) in c.bars.iter().enumerate().filter(|(i, _)| range[*i].is_finite()) {
        let mid = (b.high + b.low) / 2.0;
        let (basic_upper, basic_lower) = (mid + mult * range[i], mid - mult * range[i]);
        let close = c.bars[i.saturating_sub(1)].close;
        // Neither moves away from the price until it is crossed. NaN gives way to the new one.
        upper = if close <= upper || upper.is_nan() { basic_upper.min(upper) } else { basic_upper };
        lower = if close >= lower || lower.is_nan() { basic_lower.max(lower) } else { basic_lower };
        rising = b.close > upper || (b.close >= lower && rising);
        if rising { up[i] = lower } else { down[i] = upper }
    }
    plots(vec![plot("up", "Uptrend", up, c.ink("upColor")), plot("down", "Downtrend", down, c.ink("downColor"))])
}

fn alligator_lines(c: &Ctx, src: &[f64], kind: &str) -> [Vec<f64>; 3] {
    ["jaw", "teeth", "lips"].map(|k| shift(&c.average(kind, src, c.len(&format!("{k}Length"))), c.num(&format!("{k}Offset")) as i64))
}

fn alligator(c: &Ctx) -> IndicatorOutput {
    let [jaw, teeth, lips] = alligator_lines(c, &source(c.bars, "HL2"), "RMA");
    plots(vec![plot("jaw", "Jaw", jaw, c.ink("jawColor")), plot("teeth", "Teeth", teeth, c.ink("teethColor")), plot("lips", "Lips", lips, c.ink("lipsColor"))])
}

fn gator(c: &Ctx) -> IndicatorOutput {
    let [jaw, teeth, lips] = alligator_lines(c, &c.src(), &c.text("maType"));
    let (upper, lower) = (map(&sub(&jaw, &teeth), f64::abs), map(&sub(&teeth, &lips), f64::abs));
    let (grow, shrink) = (c.ink("growColor"), c.ink("shrinkColor"));
    let tints = |v: &[f64]| -> Inks {
        let mut growing = false;
        (0..v.len())
            .map(|i| {
                let last = if i == 0 { f64::NAN } else { v[i - 1] };
                growing = v[i] > last || (growing && !(v[i] < last));
                v[i].is_finite().then_some(if growing { grow } else { shrink })
            })
            .collect()
    };
    let (upper_ink, lower_ink) = (tints(&upper), tints(&lower));
    let out = plots(vec![
        columns("upper", "Upper Histogram (Jaw − Teeth)", upper, grow).inked(upper_ink),
        columns("lower", "Lower Histogram (Teeth − Lips)", map(&lower, |x| -x), shrink).inked(lower_ink),
    ]);
    IndicatorOutput { hlines: vec![level("zero", 0.0, c.ink("zeroColor"), Solid)], ..out }
}

// Oscillators

fn thresholds(c: &Ctx) -> [f64; 2] {
    [c.num("overbought"), c.num("oversold")]
}

fn bounded_inks(c: &Ctx) -> [Rgba; 3] {
    [c.ink("oversoldColor"), c.ink("color"), c.ink("overboughtColor")]
}

fn rsi_lines(c: &Ctx) -> IndicatorOutput {
    let shape = Bounded::new("rsi", "RSI", [100.0, 0.0], thresholds(c), bounded_inks(c), c.ink("levelsColor"));
    Bounded { width: 2.0, middle: Some(50.0), fill: Some(c.ink("fillColor")), ..shape }.out(rsi(&c.src(), c.len("length")))
}

fn stochastic(c: &Ctx, of: [&[f64]; 3], len: usize) -> IndicatorOutput {
    let k = sma(&stoch(of[0], of[1], of[2], len), c.len("kSmoothing"));
    let d = sma(&k, c.len("dLength"));
    let [high, low] = thresholds(c);
    let bars = k.len();
    IndicatorOutput {
        plots: vec![plot("k", "%K", k, c.ink("kColor")), plot("d", "%D", d, c.ink("dColor")), anchor("obAnchor", bars, high), anchor("osAnchor", bars, low)],
        bands: vec![band("band", "obAnchor", "osAnchor", c.ink("fillColor"))],
        hlines: vec![level("overbought", high, NEUTRAL, Dashed), level("oversold", low, NEUTRAL, Dashed)],
        ..Default::default()
    }
}

/// Four tones: which side of zero, and whether it grew there.
fn momentum_inks(v: &[f64], [grow_above, fall_above, grow_below, fall_below]: [Rgba; 4]) -> Inks {
    inks(v, |i, x| match (x >= 0.0, x > before(v, i)) {
        (true, true) => grow_above,
        (true, false) => fall_above,
        (false, true) => grow_below,
        (false, false) => fall_below,
    })
}

fn macd(c: &Ctx) -> IndicatorOutput {
    let src = c.src();
    let line = sub(&ema(&src, c.len("fastLength")), &ema(&src, c.len("slowLength")));
    let signal = ema(&line, c.len("signalLength"));
    let hist = sub(&line, &signal);
    let tints = momentum_inks(&hist, ["growAboveColor", "fallAboveColor", "growBelowColor", "fallBelowColor"].map(|k| c.ink(k)));
    IndicatorOutput {
        hlines: vec![level("zero", 0.0, NEUTRAL, Dashed)],
        ..plots(vec![
            columns("hist", "Histogram", hist, BULLISH).inked(tints),
            plot("macd", "MACD", line, c.ink("color")),
            plot("signal", "Signal", signal, c.ink("signalColor")),
        ])
    }
}

fn ppo(c: &Ctx) -> IndicatorOutput {
    let (src, kind) = (c.src(), c.text("maType"));
    let (fast, slow) = (c.average(&kind, &src, c.len("fastLength")), c.average(&kind, &src, c.len("slowLength")));
    let line = zip(&fast, &slow, |f, s| if s == 0.0 { f64::NAN } else { ((f - s) / s) * 100.0 });
    let signal = c.average(&c.text("signalType"), &line, c.len("signalLength"));
    let hist = sub(&line, &signal);
    let (bull, bear) = (c.ink("bullColor"), c.ink("bearColor"));
    let shape = Centered::new("ppo", "PPO Line", [bull, bear, bear], faded(NEUTRAL, 90.0));
    let mut out = Centered { fill: c.on("gradientFill"), extra: vec![plot("signal", "Signal Line", signal, c.ink("signalColor"))], ..shape }.out(line);
    if c.on("showHistogram") {
        let tints = inks(&hist, |i, x| {
            let last = before(&hist, i);
            let (ink, grows) = if x >= 0.0 { (bull, x > last) } else { (bear, x < last) };
            faded(ink, if grows { 40.0 } else { 70.0 })
        });
        out.plots.insert(0, columns("hist", "Histogram", hist, bull).inked(tints));
    }
    out
}

fn awesome(c: &Ctx) -> IndicatorOutput {
    let mid = source(c.bars, "HL2");
    let values = sub(&sma(&mid, 5), &sma(&mid, 34));
    let (rising, falling) = (c.ink("risingColor"), c.ink("fallingColor"));
    let tints = inks(&values, |i, x| if x > before(&values, i) { rising } else { falling });
    IndicatorOutput { hlines: vec![level("zero", 0.0, c.ink("zeroColor"), Dashed)], ..plots(vec![columns("ao", "AO", values, rising).inked(tints)]) }
}

fn cci(c: &Ctx) -> IndicatorOutput {
    let (len, src) = (c.len("length"), c.src());
    let off = sub(&src, &sma(&src, len));
    let values = zip(&off, &mean_dev(&src, len), |x, d| if d == 0.0 { 0.0 } else { x / (0.015 * d) });
    let ink = c.ink("levelsColor");
    let levels = vec![level("upper", c.num("upper"), ink, Dashed), level("lower", c.num("lower"), ink, Dashed)];
    Centered { zero_style: Dotted, levels, ..Centered::new("cci", "CCI", trio(c), ink) }.out(values)
}

fn williams_r(c: &Ctx) -> IndicatorOutput {
    let len = c.len("length");
    let (hh, ll) = (highest(&c.high(), len), lowest(&c.low(), len));
    let range = zip(&hh, &ll, |h, l| if h > l { h - l } else { f64::NAN });
    let values = zip(&zip(&hh, &c.src(), |h, x| -100.0 * (h - x)), &range, |a, r| a / r);
    Bounded::new("wr", "%R", [0.0, -100.0], thresholds(c), bounded_inks(c), NEUTRAL).out(values)
}

fn chande_momentum(c: &Ctx) -> IndicatorOutput {
    let values = cmo(&c.src(), c.len("length"));
    let (inks, ink, [high, low], bars) = (trio(c), c.ink("levelsColor"), thresholds(c), values.len());
    let levels = vec![level("overbought", high, ink, Dashed), level("oversold", low, ink, Dashed)];
    let mut out = Centered { zero_style: Dotted, levels, ..Centered::new("cmo", "CMO", inks, ink) }.out(values);
    zones(&mut out, bars, [high, low], [100.0, -100.0], [inks[1], inks[0]], 92.0);
    out
}

fn connors(c: &Ctx) -> IndicatorOutput {
    let close = c.close();
    let mut streak = vec![0.0f64; close.len()];
    for i in 1..close.len() {
        streak[i] = match close[i] - close[i - 1] {
            d if d > 0.0 => streak[i - 1].max(0.0) + 1.0,
            d if d < 0.0 => streak[i - 1].min(0.0) - 1.0,
            _ => 0.0,
        };
    }
    let (price, streak) = (rsi(&close, c.len("rsiLength")), rsi(&streak, c.len("streakLength")));
    let rank = percent_rank(&roc(&close, 1), c.len("rankLength"));
    let values = zip(&zip(&price, &streak, |a, b| a + b), &rank, |a, b| (a + b) / 3.0);
    Bounded { wash: true, ..Bounded::new("crsi", "Connors RSI", [100.0, 0.0], thresholds(c), bounded_inks(c), c.ink("levelsColor")) }.out(values)
}

fn fisher(c: &Ctx) -> IndicatorOutput {
    let (len, mid) = (c.len("length"), source(c.bars, "HL2"));
    let (high, low) = (highest(&mid, len), lowest(&mid, len));
    let (mut position, mut value) = (0.0f64, 0.0f64);
    let step = |i: usize| {
        if !high[i].is_finite() {
            return f64::NAN;
        }
        let raw = if high[i] > low[i] { (mid[i] - low[i]) / (high[i] - low[i]) - 0.5 } else { 0.0 };
        position = 0.66 * raw + 0.67 * position;
        if position.abs() > 0.99 {
            position = 0.999 * position.signum();
        }
        value = 0.5 * ((1.0 + position) / (1.0 - position)).ln() + 0.5 * value;
        value
    };
    let values: Vec<f64> = (0..mid.len()).map(step).collect();
    let trigger = shift(&values, 1);
    let (ink, neutral) = (trio(c), c.ink("color"));
    let (line, fill) = crossing(&values, &trigger, ink, 80.0);
    IndicatorOutput {
        plots: vec![plot("fisher", "Fisher", values, neutral).wide(2.0).inked(line), plot("trigger", "Trigger", trigger, c.ink("triggerColor"))],
        bands: vec![BandFill { colors: Some(fill), ..band("spread", "fisher", "trigger", faded(neutral, 80.0)) }],
        hlines: vec![level("upper", 1.5, NEUTRAL, Dashed), level("lower", -1.5, NEUTRAL, Dashed), level("zero", 0.0, NEUTRAL, Dotted)],
        ..Default::default()
    }
}

/// Colours of a line by its side of another, and of the space between them.
fn crossing(v: &[f64], other: &[f64], ink: [Rgba; 3], fade: f64) -> (Inks, Inks) {
    (inks(v, |i, x| side(x, other[i], ink)), inks(v, |i, x| faded(side(x, other[i], ink), fade)))
}

fn trix(c: &Ctx) -> IndicatorOutput {
    let len = c.len("length");
    let values = roc(&ema(&ema(&ema(&c.close(), len), len), len), 1);
    let signal = plot("signal", "Signal", ema(&values, c.len("signalLength")), c.ink("signalColor"));
    Centered { extra: vec![signal], ..Centered::new("trix", "TRIX", trio(c), NEUTRAL) }.out(values)
}

/// Twice smoothed momentum over the same of its size.
fn strength(c: &Ctx) -> Vec<f64> {
    let (long, short, momentum) = (c.len("longLength"), c.len("shortLength"), change(&c.close(), 1));
    let smooth = |v: &[f64]| ema(&ema(v, long), short);
    zip(&smooth(&momentum), &smooth(&map(&momentum, f64::abs)), |a, b| if b == 0.0 { 0.0 } else { a / b })
}

fn tsi(c: &Ctx) -> IndicatorOutput {
    let values = map(&strength(c), |x| 100.0 * x);
    let signal = plot("signal", "Signal", ema(&values, c.len("signalLength")), c.ink("signalColor"));
    Centered { extra: vec![signal], ..Centered::new("tsi", "TSI", trio(c), NEUTRAL) }.out(values)
}

fn smi_ergodic(c: &Ctx) -> IndicatorOutput {
    let values = strength(c);
    let signal = ema(&values, c.len("signalLength"));
    let (grow, fall, neutral) = (c.ink("growColor"), c.ink("fallColor"), c.ink("color"));
    let zero = vec![level("zero", 0.0, faded(NEUTRAL, 50.0), Dashed)];
    if c.text("display") == "Oscillator" {
        let osc = sub(&values, &signal);
        let tints = inks(&osc, |i, x| if x > before(&osc, i) { grow } else { fall });
        return IndicatorOutput { hlines: zero, ..plots(vec![columns("osc", "Oscillator", osc, grow).inked(tints)]) };
    }
    let (line, fill) = crossing(&values, &signal, [grow, fall, neutral], 75.0);
    IndicatorOutput {
        plots: vec![plot("smi", "SMI", values, neutral).inked(line), plot("signal", "Signal", signal, c.ink("signalColor"))],
        bands: vec![BandFill { colors: Some(fill), ..band("spread", "smi", "signal", faded(neutral, 75.0)) }],
        hlines: zero,
        ..Default::default()
    }
}

fn schaff(c: &Ctx) -> IndicatorOutput {
    let (len, factor, src) = (c.len("cycleLength"), c.num("factor"), c.src());
    let place = |v: &[f64]| -> Vec<f64> {
        let (low, high) = (lowest(v, len), highest(v, len));
        let mut last = f64::NAN;
        let step = |i: usize| {
            if !low[i].is_finite() {
                return f64::NAN;
            }
            if high[i] > low[i] {
                last = (100.0 * (v[i] - low[i])) / (high[i] - low[i]);
            }
            last
        };
        (0..v.len()).map(step).collect()
    };
    let smooth = |v: &[f64]| -> Vec<f64> {
        let mut last = f64::NAN;
        let step = |&x: &f64| {
            if !x.is_finite() {
                return f64::NAN;
            }
            last = if last.is_finite() { last + factor * (x - last) } else { x };
            last
        };
        v.iter().map(step).collect()
    };
    let line = sub(&ema(&src, c.len("fastLength")), &ema(&src, c.len("slowLength")));
    let values = smooth(&place(&smooth(&place(&line))));
    let (bull, bear, ink) = (c.ink("bullColor"), c.ink("bearColor"), c.ink("levelsColor"));
    let tint = |_, x| if x > 50.0 { bull } else { bear };
    let mut out = plots(vec![plot("stc", "Schaff Trend Cycle", values.clone(), bear).wide(2.0).inked(inks(&values, tint))]);
    if c.on("gradientFill") {
        out.plots.push(anchor("midAnchor", values.len(), 50.0));
        out.bands.push(washed("wash", "stc", "midAnchor", wash(&values, 50.0, 50.0, tint)));
    }
    out.hlines = vec![
        level("upper", c.num("upper"), faded(ink, 25.0), Dashed),
        level("lower", c.num("lower"), faded(ink, 25.0), Dashed),
        level("midline", 50.0, faded(ink, 60.0), Dotted),
    ];
    out
}

fn know_sure_thing(c: &Ctx) -> IndicatorOutput {
    let close = c.close();
    let mut values = vec![0.0; close.len()];
    for n in 1..=4 {
        let part = sma(&roc(&close, c.len(&format!("rocLength{n}"))), c.len(&format!("smaLength{n}")));
        values = zip(&values, &part, |a, b| a + b * f64::from(n));
    }
    let bull = c.ink("bullColor");
    let signal = plot("signal", "Signal", sma(&values, c.len("signalLength")), c.ink("signalColor"));
    Centered { fade: 60.0, extra: vec![signal], ..Centered::new("kst", "KST", [bull, c.ink("bearColor"), bull], NEUTRAL) }.out(values)
}

fn coppock(c: &Ctx) -> IndicatorOutput {
    let src = c.src();
    let values = wma(&zip(&roc(&src, c.len("longRoc")), &roc(&src, c.len("shortRoc")), |a, b| a + b), c.len("wmaLength"));
    Centered::new("coppock", "Coppock Curve", trio(c), c.ink("zeroColor")).out(values)
}

fn detrended(c: &Ctx) -> IndicatorOutput {
    let (len, src) = (c.len("length"), c.src());
    let (back, basis) = ((len / 2 + 1) as i64, sma(&src, len));
    let values = if c.on("centered") { shift(&sub(&shift(&src, back), &basis), -back) } else { sub(&src, &shift(&basis, back)) };
    Centered::new("dpo", "DPO", trio(c), c.ink("zeroColor")).out(values)
}

fn rate_of_change(c: &Ctx) -> IndicatorOutput {
    let (len, src) = (c.len("length"), c.src());
    let values = if c.text("mode") == "Momentum" { change(&src, len) } else { roc(&src, len) };
    Centered { fill: c.on("gradientFill"), ..Centered::new("roc", "ROC", trio(c), NEUTRAL) }.out(values)
}

fn ultimate(c: &Ctx) -> IndicatorOutput {
    let last = |i: usize| c.bars[i.saturating_sub(1)].close;
    let floor = |i: usize| c.bars[i].low.min(last(i));
    let pressure: Vec<f64> = (0..c.bars.len()).map(|i| c.bars[i].close - floor(i)).collect();
    let range: Vec<f64> = (0..c.bars.len()).map(|i| c.bars[i].high.max(last(i)) - floor(i)).collect();
    let [fast, middle, slow] = ["fastLength", "middleLength", "slowLength"].map(|k| {
        let len = c.len(k);
        zip(&sum(&pressure, len), &sum(&range, len), |a, b| if b == 0.0 { f64::NAN } else { a / b })
    });
    let values = zip(&zip(&fast, &middle, |x, y| 4.0 * x + 2.0 * y), &slow, |a, z| (100.0 * (a + z)) / 7.0);
    Bounded { fade: 91.0, ..Bounded::new("uo", "UO", [100.0, 0.0], thresholds(c), bounded_inks(c), c.ink("levelsColor")) }.out(values)
}

fn vigor(c: &Ctx) -> IndicatorOutput {
    let len = c.len("length");
    let (body, range) = (swma(&c.of(|b| b.close - b.open)), swma(&c.of(|b| b.high - b.low)));
    let line = zip(&sum(&body, len), &sum(&range, len), |a, b| if b == 0.0 { 0.0 } else { a / b });
    let signal = swma(&line);
    IndicatorOutput {
        hlines: vec![level("zero", 0.0, faded(NEUTRAL, 50.0), Dashed)],
        ..plots(vec![plot("rvgi", "RVGI", line, c.ink("color")), plot("signal", "Signal", signal, c.ink("signalColor"))])
    }
}

fn relative_volatility(c: &Ctx) -> IndicatorOutput {
    let close = c.close();
    let (sigma, d) = (stdev(&close, c.len("stdevLength")), change(&close, 1));
    let (up, down) = (zip(&sigma, &d, |s, x| if x > 0.0 { s } else { 0.0 }), zip(&sigma, &d, |s, x| if x < 0.0 { s } else { 0.0 }));
    let (len, kind) = (c.len("smoothLength"), c.text("smoothType"));
    let values = zip(&c.average(&kind, &up, len), &c.average(&kind, &down, len), |u, w| if u + w == 0.0 { 0.0 } else { (100.0 * u) / (u + w) });
    Bounded { width: 2.0, ..Bounded::new("rvi", "RVI", [100.0, 0.0], thresholds(c), bounded_inks(c), NEUTRAL) }.out(values)
}

fn balance_of_power(c: &Ctx) -> IndicatorOutput {
    let raw = c.of(|b| if b.high == b.low { 0.0 } else { (b.close - b.open) / (b.high - b.low) });
    let values = if c.on("smoothing") { sma(&raw, c.len("smoothLength")) } else { raw };
    Centered { fade: 60.0, ..Centered::new("bop", "BOP", trio(c), NEUTRAL) }.out(values)
}

fn elder_ray(c: &Ctx) -> IndicatorOutput {
    let basis = ema(&c.close(), c.len("length"));
    IndicatorOutput {
        hlines: vec![level("zero", 0.0, faded(NEUTRAL, 30.0), Dashed)],
        ..plots(vec![
            columns("bull", "Bull Power", sub(&c.high(), &basis), c.ink("bullColor")),
            columns("bear", "Bear Power", sub(&c.low(), &basis), c.ink("bearColor")),
        ])
    }
}

fn squeeze(c: &Ctx) -> IndicatorOutput {
    let (len, src) = (c.len("length"), c.src());
    let (bb, kc) = (c.num("bbMult"), c.num("kcMult"));
    let (basis, dev, range) = (sma(&src, len), map(&stdev(&src, len), |x| x * bb), map(&c.atr(len), |x| x * kc));
    let middle = zip(&highest(&c.high(), len), &lowest(&c.low(), len), |h, l| (h + l) / 2.0);
    let momentum = linreg(&sub(&src, &zip(&middle, &basis, |d, b| (d + b) / 2.0)), len, 0.0);
    // 1 while the bands are inside the channel, 0 while outside.
    let state = zip(&dev, &range, |d, r| f64::from(u8::from(d < r)));
    let (bull, bear, on, off) = (c.ink("bullColor"), c.ink("bearColor"), c.ink("squeezeOnColor"), c.ink("squeezeOffColor"));
    let tints = momentum_inks(&momentum, [bull, faded(bull, 60.0), faded(bear, 60.0), bear]);
    let dots = plot("state", "Squeeze State", map(&state, |_| 0.0), off).drawn(PlotStyle::Circles).wide(2.0);
    let mut out = plots(vec![columns("mom", "Momentum", momentum.clone(), bull).inked(tints), dots.inked(inks(&state, |_, s| if s > 0.0 { on } else { off }))]);
    if c.on("markFires") {
        let fires = zip(&state, &shift(&state, 1), |now, last| if now == 0.0 && last == 1.0 { 0.0 } else { f64::NAN });
        let tints = inks(&fires, |i, _| match momentum[i] {
            m if !m.is_finite() => off,
            m if m >= 0.0 => bull,
            _ => bear,
        });
        out.plots.push(plot("fire", "Squeeze Fire", fires, off).drawn(PlotStyle::Cross).wide(3.0).inked(tints));
    }
    out
}

// Trend

fn aroon(c: &Ctx) -> IndicatorOutput {
    let len = c.len("length");
    let share = |v: Vec<f64>| map(&v, |x| (100.0 * (len as f64 - x)) / len as f64);
    plots(vec![
        plot("up", "Aroon Up", share(bars_since(&c.high(), len, |x, best| x >= best)), c.ink("upColor")),
        plot("down", "Aroon Down", share(bars_since(&c.low(), len, |x, best| x <= best)), c.ink("downColor")),
    ])
}

fn directional(c: &Ctx) -> IndicatorOutput {
    let len = c.len("diLength");
    let moves = |f: fn(&Ohlcv, &Ohlcv) -> f64| -> Vec<f64> { (0..c.bars.len()).map(|i| if i == 0 { f64::NAN } else { f(&c.bars[i], &c.bars[i - 1]) }).collect() };
    let (up, down) = (moves(|b, p| b.high - p.high), moves(|b, p| p.low - b.low));
    let range = c.atr(len);
    let share = |a: &[f64], b: &[f64]| zip(&rma(&zip(a, b, |a, b| if a > b && a > 0.0 { a } else { 0.0 }), len), &range, |d, r| if r == 0.0 { 0.0 } else { (100.0 * d) / r });
    let (plus, minus) = (share(&up, &down), share(&down, &up));
    let dx = zip(&plus, &minus, |p, m| if p + m == 0.0 { 0.0 } else { (100.0 * (p - m).abs()) / (p + m) });
    let values = rma(&dx, c.len("adxLength"));
    let (plus_ink, minus_ink, ink, key) = (c.ink("plusDiColor"), c.ink("minusDiColor"), c.ink("adxColor"), c.num("keyLevel"));
    let tints = inks(&values, |i, x| match x <= key {
        true => ink,
        false if plus[i] > minus[i] => plus_ink,
        false => minus_ink,
    });
    IndicatorOutput {
        hlines: vec![level("keyLevel", key, NEUTRAL, Dashed)],
        ..plots(vec![
            plot("plusDi", "+DI", plus, faded(plus_ink, 30.0)),
            plot("minusDi", "−DI", minus, faded(minus_ink, 30.0)),
            plot("adx", "ADX", values, ink).wide(2.0).inked(tints),
        ])
    }
}

fn vortex(c: &Ctx) -> IndicatorOutput {
    let (len, n) = (c.len("length"), c.bars.len());
    let range = sum(&true_range(c.bars), len);
    let line = |f: fn(&Ohlcv, &Ohlcv) -> f64| {
        let moves: Vec<f64> = (0..n).map(|i| if i == 0 { f64::NAN } else { f(&c.bars[i], &c.bars[i - 1]).abs() }).collect();
        zip(&sum(&moves, len), &range, |v, t| if t == 0.0 { f64::NAN } else { v / t })
    };
    IndicatorOutput {
        hlines: vec![level("baseline", 1.0, c.ink("baselineColor"), Dotted)],
        ..plots(vec![plot("viPlus", "VI+", line(|b, p| b.high - p.low), c.ink("plusColor")), plot("viMinus", "VI−", line(|b, p| b.low - p.high), c.ink("minusColor"))])
    }
}

// Volatility

/// A line washed down to zero in its own colours.
fn to_zero(id: &str, title: &str, values: Vec<f64>, fallback: Rgba, fade: f64, width: f32, tint: impl Fn(usize, f64) -> Rgba) -> IndicatorOutput {
    IndicatorOutput {
        plots: vec![plot(id, title, values.clone(), fallback).wide(width).inked(inks(&values, &tint)), anchor("zeroAnchor", values.len(), 0.0)],
        bands: vec![washed("wash", id, "zeroAnchor", wash(&values, 0.0, fade, tint))],
        ..Default::default()
    }
}

fn expanding(c: &Ctx, id: &str, title: &str, values: Vec<f64>, fade: f64) -> IndicatorOutput {
    let (calm, wide) = (c.ink("color"), c.ink("expandColor"));
    let line = values.clone();
    to_zero(id, title, values, calm, fade, 1.0, move |i, x| if x > before(&line, i) { wide } else { calm })
}

fn log_changes(v: &[f64]) -> Vec<f64> {
    change(&map(v, f64::ln), 1)
}

fn historical_volatility(c: &Ctx) -> IndicatorOutput {
    let (len, moves) = (c.len("length"), log_changes(&c.close()));
    let n = len as f64;
    let factor = if c.on("annualize") { c.num("periodsPerYear").sqrt() } else { 1.0 };
    let values = zip(&sum(&map(&moves, |r| r * r), len), &sum(&moves, len), |sq, s| ((sq - n * (s / n) * (s / n)).max(0.0) / (n - 1.0)).sqrt() * factor * 100.0);
    let (low, high, ink) = (lowest(&values, 100), highest(&values, 100), c.ink("color"));
    to_zero("hv", "Historical Volatility", values, ink, 75.0, 2.0, move |i, x| blend(x, low[i], high[i], NEUTRAL, ink))
}

fn chaikin_volatility(c: &Ctx) -> IndicatorOutput {
    let range = ema(&c.of(|b| b.high - b.low), c.len("emaLength"));
    let (calm, wide) = (c.ink("color"), c.ink("expansionColor"));
    Centered::new("chv", "Chaikin Volatility", [wide, calm, calm], NEUTRAL).out(roc(&range, c.len("rocLength")))
}

fn mass_index(c: &Ctx) -> IndicatorOutput {
    let len = c.len("emaLength");
    let single = ema(&c.of(|b| b.high - b.low), len);
    let values = sum(&zip(&single, &ema(&single, len), |a, b| if b == 0.0 { 1.0 } else { a / b }), c.len("length"));
    let (setup, trigger) = (c.num("setupLevel"), c.num("triggerLevel"));
    let (calm, armed_ink, ink, bars) = (c.ink("color"), c.ink("armedColor"), c.ink("levelsColor"), values.len());
    let mut armed = false;
    let step = |&x: &f64| {
        armed = x > setup || (armed && !(x < trigger));
        x.is_finite().then_some(if armed { armed_ink } else { calm })
    };
    let tints = values.iter().map(step).collect();
    IndicatorOutput {
        plots: vec![plot("mi", "Mass Index", values, calm).inked(tints), anchor("setupAnchor", bars, setup), anchor("triggerAnchor", bars, trigger)],
        bands: vec![band("bulge", "setupAnchor", "triggerAnchor", faded(armed_ink, 90.0))],
        hlines: vec![level("setup", setup, ink, Dashed), level("trigger", trigger, ink, Dashed)],
        ..Default::default()
    }
}

fn ulcer(c: &Ctx) -> IndicatorOutput {
    let (len, src) = (c.len("length"), c.src());
    let mut values = vec![f64::NAN; src.len()];
    let mut drawdown = values.clone();
    for i in len.max(1) - 1..src.len() {
        let (mut peak, mut squares, mut last) = (f64::NEG_INFINITY, 0.0, 0.0);
        for &price in &src[i + 1 - len..=i] {
            peak = peak.max(price);
            last = (100.0 * (price - peak)) / peak;
            squares += last * last;
        }
        if peak > 0.0 {
            (values[i], drawdown[i]) = ((squares / len as f64).sqrt(), last);
        }
    }
    let (calm, stress, threshold) = (c.ink("color"), c.ink("stressColor"), c.num("threshold"));
    let tint = |_, x| if threshold > 0.0 { blend(x, 0.0, threshold, calm, stress) } else { stress };
    let mut out = plots(vec![plot("ui", "Ulcer Index", values.clone(), calm).inked(inks(&values, tint))]);
    if c.on("gradientFill") {
        out.plots.push(anchor("zeroAnchor", values.len(), 0.0));
        out.bands.push(washed("wash", "ui", "zeroAnchor", wash(&values, 0.0, 50.0, tint)));
    }
    if c.on("showDrawdown") {
        out.plots.push(columns("dd", "Drawdown %", drawdown, c.ink("drawdownColor")));
    }
    out.hlines = vec![level("zero", 0.0, faded(NEUTRAL, 50.0), Dotted), level("threshold", threshold, c.ink("thresholdColor"), Dashed)];
    out
}

fn choppiness(c: &Ctx) -> IndicatorOutput {
    let len = c.len("length");
    let span = zip(&highest(&c.high(), len), &lowest(&c.low(), len), |h, l| h - l);
    let share = |t: f64, s: f64| if s > 0.0 && t > 0.0 { (100.0 * (t / s).log10()) / (len as f64).log10() } else { f64::NAN };
    let values = zip(&sum(&true_range(c.bars), len), &span, share);
    let inks = [c.ink("trendingColor"), c.ink("color"), c.ink("choppyColor")];
    let shape = Bounded::new("chop", "CHOP", [100.0, 0.0], [c.num("upperBand"), c.num("lowerBand")], inks, NEUTRAL);
    Bounded { wash: true, fill: Some(c.ink("fillColor")), ..shape }.out(values)
}

// Volume

/// Volume signed by where the bar closed in its range.
fn money_flow(c: &Ctx) -> Vec<f64> {
    c.of(|b| if b.high == b.low { 0.0 } else { ((2.0 * b.close - b.high - b.low) / (b.high - b.low)) * b.volume })
}

fn on_balance(c: &Ctx) -> IndicatorOutput {
    let values = cum_sum(&zip(&c.volume(), &change(&c.close(), 1), |v, x| if x > 0.0 { v } else if x < 0.0 { -v } else { 0.0 }));
    let ma = c.on("smoothing").then(|| plot("ma", "Smoothing MA", c.average(&c.text("maType"), &values, c.len("maLength")), c.ink("maColor")));
    let mut out = plots(vec![plot("obv", "OBV", values, c.ink("color"))]);
    out.plots.extend(ma);
    out
}

fn accumulation(c: &Ctx) -> IndicatorOutput {
    let values = cum_sum(&money_flow(c));
    let ink = trio(c);
    let tints = c.on("slopeColoring").then(|| slope_inks(&values, ink));
    plots(vec![PlotSeries { colors: tints, ..plot("ad", "A/D", values, ink[2]) }])
}

fn chaikin_flow(c: &Ctx) -> IndicatorOutput {
    let len = c.len("length");
    let values = zip(&sum(&money_flow(c), len), &sum(&c.volume(), len), |m, v| if v == 0.0 { 0.0 } else { m / v });
    Centered::new("cmf", "CMF", trio(c), c.ink("zeroColor")).out(values)
}

fn chaikin_oscillator(c: &Ctx) -> IndicatorOutput {
    let line = cum_sum(&money_flow(c));
    Centered::new("co", "Chaikin Oscillator", trio(c), NEUTRAL).out(sub(&ema(&line, c.len("fastLength")), &ema(&line, c.len("slowLength"))))
}

fn ease_of_movement(c: &Ctx) -> IndicatorOutput {
    let div = c.num("divisor");
    let moves = change(&source(c.bars, "HL2"), 1);
    let ease = |(b, &m): (&Ohlcv, &f64)| if b.volume == 0.0 && m.is_finite() { 0.0 } else { (div * m * (b.high - b.low)) / b.volume };
    let raw: Vec<f64> = c.bars.iter().zip(&moves).map(ease).collect();
    Centered::new("eom", "EOM", trio(c), NEUTRAL).out(sma(&raw, c.len("length")))
}

/// Two colours, the first also on zero itself.
fn pair(c: &Ctx) -> [Rgba; 3] {
    [c.ink("color"), c.ink("bearColor"), c.ink("color")]
}

fn force(c: &Ctx) -> IndicatorOutput {
    let raw = zip(&change(&c.close(), 1), &c.volume(), |d, v| d * v);
    Centered { width: 2.0, fade: 60.0, ..Centered::new("force", "Force Index", pair(c), NEUTRAL) }.out(ema(&raw, c.len("length")))
}

fn klinger(c: &Ctx) -> IndicatorOutput {
    let (mut last_trend, mut sum_of_ranges, mut last_range) = (1.0, 0.0, 0.0);
    let step = |i: usize| {
        let b = &c.bars[i];
        let total = |b: &Ohlcv| b.high + b.low + b.close;
        let trend = if i > 0 && total(b) > total(&c.bars[i - 1]) { 1.0 } else { -1.0 };
        let range = b.high - b.low;
        sum_of_ranges = range + if i > 0 && trend == last_trend { sum_of_ranges } else { last_range };
        (last_trend, last_range) = (trend, range);
        if sum_of_ranges == 0.0 { 0.0 } else { b.volume * (2.0 * (range / sum_of_ranges) - 1.0).abs() * trend * 100.0 }
    };
    let force: Vec<f64> = (0..c.bars.len()).map(step).collect();
    let line = sub(&ema(&force, c.len("fastLength")), &ema(&force, c.len("slowLength")));
    let signal = plot("signal", "Signal", ema(&line, c.len("signalLength")), c.ink("signalColor"));
    Centered { fade: 60.0, extra: vec![signal], ..Centered::new("kvo", "KVO", pair(c), faded(NEUTRAL, 50.0)) }.out(line)
}

fn money_flow_index(c: &Ctx) -> IndicatorOutput {
    let (len, typical) = (c.len("length"), source(c.bars, "HLC3"));
    let (flow, d) = (zip(&typical, &c.volume(), |p, v| p * v), change(&typical, 1));
    let up = sum(&zip(&flow, &d, |f, x| if x > 0.0 { f } else { 0.0 }), len);
    let down = sum(&zip(&flow, &d, |f, x| if x < 0.0 { f } else { 0.0 }), len);
    let values = zip(&up, &down, |p, w| if p + w > 0.0 { (100.0 * p) / (p + w) } else { f64::NAN });
    let shape = Bounded::new("mfi", "MFI", [100.0, 0.0], thresholds(c), bounded_inks(c), NEUTRAL);
    Bounded { fade: 91.0, fill: Some(c.ink("fillColor")), ..shape }.out(values)
}

/// An index that follows the price only on bars whose volume passes `when(now, before)`.
fn volume_index(c: &Ctx, id: &str, title: &str, src: &[f64], single: bool, when: fn(f64, f64) -> bool) -> IndicatorOutput {
    let mut index = c.num("base");
    let step = |i: usize| {
        if i > 0 && when(c.bars[i].volume, c.bars[i - 1].volume) && src[i - 1] != 0.0 {
            index *= 1.0 + (src[i] - src[i - 1]) / src[i - 1];
        }
        index
    };
    let values: Vec<f64> = (0..c.bars.len()).map(step).collect();
    let signal = ema(&values, c.len("signalLength"));
    let (bull, bear, flat) = (c.ink("bullColor"), c.ink("bearColor"), c.ink("neutralColor"));
    let tints = inks(&values, |i, x| if single { flat } else { side(x, signal[i], [bull, bear, flat]) });
    let gradient = values.iter().zip(&signal).map(|(&x, &s)| {
        let ink = if x > s { bull } else { bear };
        let (strong, clear) = (faded(ink, 50.0), faded(ink, 100.0));
        let (top_color, bottom_color) = if x > s { (strong, clear) } else { (clear, strong) };
        (x.is_finite() && s.is_finite()).then(|| Wash { top: x.max(s), bottom: x.min(s), top_color, bottom_color })
    });
    let bands = if c.on("gradientFill") { vec![washed("regime", id, "signal", gradient.collect())] } else { Vec::new() };
    let signal = PlotSeries { pane: c.on("showSignal"), ..plot("signal", "Signal EMA", signal, c.ink("signalColor")) };
    IndicatorOutput { bands, ..plots(vec![signal, plot(id, title, values, flat).wide(2.0).inked(tints)]) }
}

fn price_volume_trend(c: &Ctx) -> IndicatorOutput {
    let close = c.close();
    let step = |i: usize| match i.checked_sub(1).map(|p| close[p]) {
        None => f64::NAN,
        Some(0.0) => 0.0,
        Some(last) => ((close[i] - last) / last) * c.bars[i].volume,
    };
    let values = cum_sum(&(0..close.len()).map(step).collect::<Vec<_>>());
    let ink = trio(c);
    let signal = c.on("showSignal").then(|| plot("signal", "Signal", c.average(&c.text("signalType"), &values, c.len("signalLength")), c.ink("signalColor")));
    let tints = slope_inks(&values, ink);
    let mut out = plots(vec![plot("pvt", "PVT", values, ink[2]).wide(2.0).inked(tints)]);
    out.plots.extend(signal);
    out
}

fn volume_oscillator(c: &Ctx) -> IndicatorOutput {
    let volume = c.volume();
    let values = zip(&ema(&volume, c.len("fastLength")), &ema(&volume, c.len("slowLength")), |f, s| if s == 0.0 { 0.0 } else { (100.0 * (f - s)) / s });
    Centered { fade: 60.0, ..Centered::new("vo", "Volume Oscillator", pair(c), NEUTRAL) }.out(values)
}

fn percentage_volume(c: &Ctx) -> IndicatorOutput {
    let volume = c.volume();
    let values = zip(&ema(&volume, c.len("fastLength")), &ema(&volume, c.len("slowLength")), |f, s| if s > 0.0 { (100.0 * (f - s)) / s } else { f64::NAN });
    let signal = ema(&values, c.len("signalLength"));
    let (up, down) = (c.ink("color"), c.ink("bearColor"));
    let mut extra = Vec::new();
    if c.on("showHistogram") {
        let hist = sub(&values, &signal);
        let tints = inks(&hist, |_, x| faded(if x > 0.0 { up } else { down }, 60.0));
        extra.push(columns("hist", "Histogram", hist, faded(up, 60.0)).inked(tints));
    }
    if c.on("showSignal") {
        extra.push(plot("signal", "Signal", signal, c.ink("signalColor")));
    }
    Centered { extra, ..Centered::new("pvo", "PVO", [up, down, down], c.ink("zeroColor")) }.out(values)
}

fn volume_flow(c: &Ctx) -> IndicatorOutput {
    let (len, coef, cap) = (c.len("length"), c.num("coef"), c.num("volCoef"));
    let (typical, volume) = (source(c.bars, "HLC3"), c.volume());
    let (noise, moves) = (stdev(&log_changes(&typical), c.len("volLength")), change(&typical, 1));
    let average = shift(&sma(&volume, len), 1);
    let signed: Vec<f64> = (0..volume.len())
        .map(|i| {
            if !noise[i].is_finite() || !moves[i].is_finite() {
                return f64::NAN;
            }
            let (cut, limited) = (coef * noise[i] * c.bars[i].close, volume[i].min(average[i] * cap));
            if moves[i] > cut {
                limited
            } else if moves[i] < -cut {
                -limited
            } else {
                0.0
            }
        })
        .collect();
    let raw = zip(&sum(&signed, len), &average, |f, a| if a > 0.0 { f / a } else { f64::NAN });
    let values = if c.on("smooth") { ema(&raw, c.len("smoothLength")) } else { raw };
    let signal = c.on("showSignal").then(|| plot("signal", "Signal Line", ema(&values, c.len("signalLength")), c.ink("signalColor")));
    let (bull, bear) = (c.ink("color"), c.ink("bearColor"));
    let shape = Centered::new("vfi", "VFI", [bull, bear, bear], faded(NEUTRAL, 90.0));
    Centered { fill: c.on("gradientFill"), extra: signal.into_iter().collect(), ..shape }.out(values)
}

fn intraday_intensity(c: &Ctx) -> IndicatorOutput {
    let (flow, bull, bear) = (money_flow(c), c.ink("color"), c.ink("bearColor"));
    if c.text("mode") == "Cumulative Line" {
        let values = cum_sum(&flow);
        let tints = slope_inks(&values, [bull, bear, bull]);
        return plots(vec![plot("ii", "Intraday Intensity", values, bull).inked(tints)]);
    }
    let len = c.len("length");
    let values = zip(&sum(&flow, len), &sum(&c.volume(), len), |m, v| if v > 0.0 { (100.0 * m) / v } else { f64::NAN });
    Centered { fill: c.on("gradientFill"), ..Centered::new("ii", "Intraday Intensity", [bull, bear, bear], faded(NEUTRAL, 90.0)) }.out(values)
}

// On the price

fn parabolic(c: &Ctx) -> IndicatorOutput {
    let (start, step, most, b) = (c.num("start"), c.num("increment"), c.num("maximum"), c.bars);
    let mut values = vec![f64::NAN; b.len()];
    if b.len() >= 2 {
        let mut long = b[1].close >= b[0].close;
        let (mut sar, mut extreme) = if long { (b[0].low, b[0].high) } else { (b[0].high, b[0].low) };
        let mut speed = start;
        for i in 1..b.len() {
            let (one, two) = (&b[i - 1], &b[i.saturating_sub(2)]);
            sar += speed * (extreme - sar);
            sar = if long { sar.min(one.low).min(two.low) } else { sar.max(one.high).max(two.high) };
            if if long { b[i].low < sar } else { b[i].high > sar } {
                long = !long;
                (sar, speed) = (extreme, start);
                extreme = if long { b[i].high } else { b[i].low };
            } else if long && b[i].high > extreme {
                (extreme, speed) = (b[i].high, most.min(speed + step));
            } else if !long && b[i].low < extreme {
                (extreme, speed) = (b[i].low, most.min(speed + step));
            }
            values[i] = sar;
        }
    }
    let (bull, bear) = (c.ink("bullColor"), c.ink("bearColor"));
    let tints = inks(&values, |i, x| if x < b[i].close { bull } else { bear });
    plots(vec![plot("sar", "SAR", values, bull).drawn(PlotStyle::Cross).inked(tints)])
}

/// Year and month (from 0) of a day count since 1970.
fn civil(days: i64) -> (i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let day = z.rem_euclid(146_097);
    let year = (day - day / 1460 + day / 36_524 - day / 146_096) / 365;
    let month = (5 * (day - (365 * year + year / 4 - year / 100)) + 2) / 153;
    let (month, next) = if month < 10 { (month + 2, 0) } else { (month - 10, 1) };
    (year + era * 400 + next, month)
}

/// Bars with the same key are of one period; days are UTC days, weeks start on Monday.
fn period(anchor: &str, time_ms: i64) -> i64 {
    let day = time_ms.div_euclid(DAY);
    let (year, month) = civil(day);
    match anchor {
        "Week" => (day + 3).div_euclid(7),
        "Month" => year * 12 + month,
        "Quarter" => year * 4 + month / 3,
        "Year" => year,
        _ => day,
    }
}

/// The usual time between two bars.
fn interval(bars: &[Ohlcv]) -> i64 {
    let mut gaps: Vec<i64> = bars.windows(2).map(|w| w[1].time_ms - w[0].time_ms).collect();
    gaps.sort_unstable();
    gaps.get(gaps.len() / 2).copied().unwrap_or(0)
}

fn vwap(c: &Ctx) -> IndicatorOutput {
    let (anchor, src, n) = (c.text("anchor"), c.src(), c.bars.len());
    let hidden = c.on("hideDwm") && interval(c.bars) >= DAY;
    let percent = c.text("bandsMode") == "Percentage";
    let mut values = vec![f64::NAN; n];
    let shown: Vec<f64> = (1..=3).filter(|i| c.on(&format!("band{i}"))).map(|i| c.num(&format!("band{i}Mult")).max(0.0)).collect();
    let mut bands = vec![(vec![f64::NAN; n], vec![f64::NAN; n]); shown.len()];
    let (mut now, mut pv, mut pv2, mut volume) = (None, 0.0, 0.0, 0.0);
    for (i, b) in c.bars.iter().enumerate().filter(|_| !hidden) {
        let key = Some(period(&anchor, b.time_ms));
        if key != now {
            (now, pv, pv2, volume) = (key, 0.0, 0.0, 0.0);
        }
        if b.volume > 0.0 {
            pv += src[i] * b.volume;
            pv2 += src[i] * src[i] * b.volume;
            volume += b.volume;
        }
        if volume <= 0.0 {
            continue;
        }
        let mean = pv / volume;
        let offset = if percent { mean / 100.0 } else { (pv2 / volume - mean * mean).max(0.0).sqrt() };
        values[i] = mean;
        for (mult, (up, down)) in shown.iter().zip(&mut bands) {
            (up[i], down[i]) = (mean + mult * offset, mean - mult * offset);
        }
    }
    let (bull, bear, fill) = (c.ink("bullColor"), c.ink("bearColor"), faded(c.ink("bandsColor"), 95.0));
    let tints = inks(&values, |i, x| if c.bars[i].close >= x { bull } else { bear });
    let mut out = plots(vec![plot("vwap", "VWAP", values, bull).inked(tints)]);
    for (i, (up, down)) in bands.into_iter().enumerate() {
        let (a, b) = (format!("up{i}"), format!("down{i}"));
        if c.on("fill") {
            out.bands.push(band(&format!("band{i}"), &a, &b, fill));
        }
        out.plots.push(plot(&a, &format!("Upper Band #{}", i + 1), up, faded(bear, 40.0)));
        out.plots.push(plot(&b, &format!("Lower Band #{}", i + 1), down, faded(bull, 40.0)));
    }
    out
}

/// The pivot and its levels R1, S1, R2, … from the period before; `open` is this period's.
fn pivot_levels(kind: &str, [high, low, close]: [f64; 3], open: f64) -> Vec<f64> {
    let (range, mean) = (high - low, (high + low + close) / 3.0);
    let around = |mid: f64, steps: &[f64]| steps.iter().flat_map(|s| [mid + s, mid - s]).collect::<Vec<_>>();
    match kind {
        "Fibonacci" => [vec![mean], around(mean, &[0.382 * range, 0.618 * range, range])].concat(),
        "Camarilla" => [vec![mean], around(close, &[12.0, 6.0, 4.0, 2.0].map(|part| 1.1 * range / part))].concat(),
        "Woodie" => {
            let p = (high + low + 2.0 * open) / 4.0;
            vec![p, 2.0 * p - low, 2.0 * p - high, p + range, p - range]
        }
        _ => vec![mean, 2.0 * mean - low, 2.0 * mean - high, mean + range, mean - range, high + 2.0 * (mean - low), low - 2.0 * (high - mean)],
    }
}

fn pivots(c: &Ctx) -> IndicatorOutput {
    let step = interval(c.bars);
    let anchor = match c.text("anchor").as_str() {
        "Daily" => "Session",
        "Weekly" => "Week",
        "Monthly" => "Month",
        "Yearly" => "Year",
        _ if step <= 15 * 60_000 => "Session",
        _ if step < DAY => "Week",
        _ if step == DAY => "Month",
        _ => "Year",
    };
    let kind = c.text("kind");
    let count = match kind.as_str() {
        "Woodie" => 5,
        "Camarilla" => 9,
        _ => 7,
    };
    let mut lines = vec![vec![f64::NAN; c.bars.len()]; count];
    let mut now: Option<(i64, [f64; 3], f64)> = None;
    let mut levels = Vec::new();
    for (i, b) in c.bars.iter().enumerate() {
        let key = period(anchor, b.time_ms);
        match &mut now {
            Some((k, [high, low, close], _)) if *k == key => {
                (*high, *low, *close) = (high.max(b.high), low.min(b.low), b.close);
                // The first bar of a period has none, so that the levels do not join up.
                levels.iter().zip(&mut lines).for_each(|(v, line)| line[i] = *v);
            }
            _ => {
                levels = now.map_or_else(Vec::new, |(_, last, _)| pivot_levels(&kind, last, b.open));
                now = Some((key, [b.high, b.low, b.close], b.open));
            }
        }
    }
    let (pivot, up, down) = (c.ink("pivotColor"), c.ink("resistanceColor"), c.ink("supportColor"));
    let line = |(i, values): (usize, Vec<f64>)| {
        let (title, ink) = match i {
            0 => ("P".to_string(), pivot),
            i if i % 2 == 1 => (format!("R{}", i / 2 + 1), up),
            i => (format!("S{}", i / 2), down),
        };
        plot(&title.to_lowercase(), &title, values, ink)
    };
    plots(lines.into_iter().enumerate().map(line).collect())
}

fn year_range(c: &Ctx) -> IndicatorOutput {
    let span = (c.num("weeks") * 7.0 * DAY as f64) as i64;
    /// The extreme of each bar's window and of all bars so far.
    fn extremes(bars: &[Ohlcv], span: i64, of: fn(&Ohlcv) -> f64, better: fn(f64, f64) -> bool) -> (Vec<f64>, Vec<f64>) {
        let mut queue = std::collections::VecDeque::<usize>::new();
        let mut ever = f64::NAN;
        let step = |(i, b): (usize, &Ohlcv)| {
            while queue.back().is_some_and(|&j| !better(of(&bars[j]), of(b))) {
                queue.pop_back();
            }
            queue.push_back(i);
            while bars[queue[0]].time_ms < b.time_ms - span {
                queue.pop_front();
            }
            if !better(ever, of(b)) {
                ever = of(b);
            }
            (of(&bars[queue[0]]), ever)
        };
        bars.iter().enumerate().map(step).unzip()
    }
    let (high, top) = extremes(c.bars, span, |b| b.high, |a, b| a > b);
    let (low, bottom) = extremes(c.bars, span, |b| b.low, |a, b| a < b);
    let step = |id: &str, title: &str, v, ink| plot(id, title, v, c.ink(ink)).drawn(PlotStyle::StepLine);
    let mut out = plots(vec![step("high", "52-Week High", high, "highColor").wide(2.0), step("low", "52-Week Low", low, "lowColor").wide(2.0)]);
    if c.on("showAllTime") {
        out.plots.extend([step("ath", "All-Time High", top, "allTimeColor"), step("atl", "All-Time Low", bottom, "allTimeColor")]);
    }
    out
}

fn zigzag(c: &Ctx) -> IndicatorOutput {
    let (dev, depth, bars) = (c.num("deviation") / 100.0, c.num("depth") as i64, c.bars);
    let mut turns: Vec<(usize, f64)> = Vec::new();
    if bars.len() > 1 {
        let mut up = bars[1].close >= bars[0].close;
        let mut last = (0, if up { bars[0].high } else { bars[0].low });
        for (i, b) in bars.iter().enumerate().skip(1) {
            let far = last.0 as i64 - turns.last().map_or(-depth, |t| t.0 as i64) >= depth;
            if if up { b.high >= last.1 } else { b.low <= last.1 } {
                last = (i, if up { b.high } else { b.low });
            } else if far && if up { b.low <= last.1 * (1.0 - dev) } else { b.high >= last.1 * (1.0 + dev) } {
                turns.push(last);
                up = !up;
                last = (i, if up { b.high } else { b.low });
            }
        }
        // The leg still being made.
        turns.push(last);
    }
    let (bull, bear, width) = (c.ink("bullColor"), c.ink("bearColor"), c.num("lineWidth") as f32);
    let leg = |(k, w): (usize, &[(usize, f64)])| OverlayLine {
        id: format!("leg{}", k + 1),
        x1: w[0].0 as f64,
        y1: w[0].1,
        x2: w[1].0 as f64,
        y2: w[1].1,
        x_is_time: false,
        color: ink::hex(if w[1].1 >= w[0].1 { bull } else { bear }),
        width,
        style: Solid,
    };
    IndicatorOutput { lines: turns.windows(2).enumerate().map(leg).collect(), ..Default::default() }
}

/// Highs over, and lows under, `periods` bars on each side. Of equal bars in a row the last one is
/// marked. The newest bar still forms, so it confirms nothing yet.
fn fractals(c: &Ctx) -> IndicatorOutput {
    let side = c.len("periods");
    let marks = |value: fn(&Ohlcv) -> f64| {
        let v: Vec<f64> = c.bars.iter().map(value).collect();
        let mut out = vec![f64::NAN; v.len()];
        for i in side..v.len().saturating_sub(side + 1) {
            if !v[i + 1..=i + side].iter().all(|&x| x < v[i]) {
                continue;
            }
            let first = v[..i].iter().rposition(|&x| x != v[i]).map_or(0, |k| k + 1);
            if first >= side && v[first - side..first].iter().all(|&x| x < v[i]) {
                out[i] = v[i];
            }
        }
        out
    };
    let highs = marks(|b| b.high);
    let lows = marks(|b| -b.low).into_iter().map(|x| -x).collect();
    let mark = |id, title, values, key, style| PlotSeries { legend: false, ..plot(id, title, values, c.ink(key)).drawn(style) };
    plots(vec![mark("up", "Up Fractal", highs, "upColor", PlotStyle::MarkAbove), mark("down", "Down Fractal", lows, "downColor", PlotStyle::MarkBelow)])
}

/// What indicator `id` plots; None for one that is not in the catalog.
pub fn compute(id: &str, c: &Ctx) -> Option<IndicatorOutput> {
    let c = &c;
    Some(match id {
        "sma" => fixed_average(c, "sma", "SMA", sma),
        "ema" => fixed_average(c, "ema", "EMA", ema),
        "moving-average" => moving_average(c),
        "rma" => slope_line(c, "rma", "RMA", rma(&c.src(), c.len("length"))),
        "zlema" => zlema(c),
        "vidya" => vidya(c),
        "ma-envelope" => envelope(c),
        "lsma" => slope_line(c, "lsma", "LSMA", linreg(&c.src(), c.len("length"), c.num("offset").trunc())),
        "linear-regression-slope" => regression_slope(c),
        "bollinger-bands" => bollinger_bands(c),
        "percent-b" => percent_b(c),
        "bandwidth" => bandwidth(c),
        "keltner-channels" => keltner(c),
        "donchian-channels" => donchian(c),
        "chandelier-exit" => chandelier(c),
        "chande-kroll-stop" => chande_kroll(c),
        "supertrend" => supertrend(c),
        "williams-alligator" => alligator(c),
        "gator-oscillator" => gator(c),
        "rsi" => rsi_lines(c),
        "stochastic" => stochastic(c, [&c.close(), &c.high(), &c.low()], c.len("kLength")),
        "stochastic-rsi" => {
            let r = rsi(&c.src(), c.len("rsiLength"));
            stochastic(c, [&r, &r, &r], c.len("stochLength"))
        }
        "macd" => macd(c),
        "ppo" => ppo(c),
        "awesome-oscillator" => awesome(c),
        "commodity-channel-index" => cci(c),
        "williams-percent-r" => williams_r(c),
        "chande-momentum-oscillator" => chande_momentum(c),
        "connors-rsi" => connors(c),
        "fisher-transform" => fisher(c),
        "trix" => trix(c),
        "true-strength-index" => tsi(c),
        "smi-ergodic" => smi_ergodic(c),
        "schaff-trend-cycle" => schaff(c),
        "know-sure-thing" => know_sure_thing(c),
        "coppock-curve" => coppock(c),
        "detrended-price-oscillator" => detrended(c),
        "rate-of-change" => rate_of_change(c),
        "ultimate-oscillator" => ultimate(c),
        "relative-vigor-index" => vigor(c),
        "relative-volatility-index" => relative_volatility(c),
        "balance-of-power" => balance_of_power(c),
        "elder-ray" => elder_ray(c),
        "ttm-squeeze" => squeeze(c),
        "aroon" => aroon(c),
        "average-directional-index" => directional(c),
        "vortex-indicator" => vortex(c),
        "average-true-range" => expanding(c, "atr", "ATR", c.average(&c.text("smoothing"), &true_range(c.bars), c.len("length")), 75.0),
        "historical-volatility" => historical_volatility(c),
        "chaikin-volatility" => chaikin_volatility(c),
        "mass-index" => mass_index(c),
        "standard-deviation" => expanding(c, "stdev", "Standard Deviation", stdev(&c.src(), c.len("length")), 80.0),
        "ulcer-index" => ulcer(c),
        "choppiness-index" => choppiness(c),
        "on-balance-volume" => on_balance(c),
        "accumulation-distribution" => accumulation(c),
        "chaikin-money-flow" => chaikin_flow(c),
        "chaikin-oscillator" => chaikin_oscillator(c),
        "ease-of-movement" => ease_of_movement(c),
        "force-index" => force(c),
        "klinger-oscillator" => klinger(c),
        "money-flow-index" => money_flow_index(c),
        "negative-volume-index" => volume_index(c, "nvi", "NVI", &c.close(), c.text("colorMode") == "Single Color", |v, last| v < last),
        "positive-volume-index" => volume_index(c, "pvi", "PVI", &c.src(), false, |v, last| v > last),
        "price-volume-trend" => price_volume_trend(c),
        "volume-oscillator" => volume_oscillator(c),
        "pvo" => percentage_volume(c),
        "volume-flow-indicator" => volume_flow(c),
        "intraday-intensity" => intraday_intensity(c),
        "parabolic-sar" => parabolic(c),
        "vwap" => vwap(c),
        "pivot-points" => pivots(c),
        "52-week-high-low" => year_range(c),
        "zigzag" => zigzag(c),
        "williams-fractal" => fractals(c),
        _ => return None,
    })
}
