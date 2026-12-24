#![allow(dead_code)]
use serde_json::Value;
use zentra_indicators::shared::days_from_civil;
use zentra_indicators::*;

pub const MIN: i64 = 60_000;
pub const HOUR: i64 = 3_600_000;

/// A UTC moment in ms; the month counts from 1.
pub fn utc(y: i64, m: i64, d: i64, h: i64, min: i64) -> i64 {
    days_from_civil(y, m, d) * 86_400_000 + h * HOUR + min * MIN
}

pub fn bar(time_ms: i64, open: f64, high: f64, low: f64, close: f64) -> Ohlcv {
    Ohlcv { time_ms, open, high, low, close, volume: 1.0 }
}

/// An indicator on a chart, as the app would drive it.
pub struct Chart {
    pub ind: Box<dyn Indicator>,
    pub bars: Vec<Ohlcv>,
    pub symbol: &'static str,
    pub timeframe: &'static str,
    pub live: bool,
    pub now: i64,
}

impl Chart {
    pub fn new(type_id: &str, bars: Vec<Ohlcv>, timeframe: &'static str, inputs: Value) -> Chart {
        let d = catalogue().into_iter().find(|d| d.type_id == type_id).unwrap();
        let ind = d.create(&inputs_from_json(&inputs), timeframe);
        Chart { ind, bars, symbol: "EURUSD", timeframe, live: true, now: 0 }
    }
    pub fn update(&mut self) -> Output {
        let ctx = Context { bars: &self.bars, symbol: self.symbol, timeframe: self.timeframe, live: self.live, now_ms: self.now };
        self.ind.update(&ctx)
    }
    pub fn compute(&mut self) -> Output {
        let ctx = Context { bars: &self.bars, symbol: self.symbol, timeframe: self.timeframe, live: self.live, now_ms: self.now };
        self.ind.compute(&ctx)
    }
    pub fn supply(&mut self, id: u64, answers: Vec<Vec<Ohlcv>>) {
        let ctx = Context { bars: &self.bars, symbol: self.symbol, timeframe: self.timeframe, live: self.live, now_ms: self.now };
        self.ind.supply(&ctx, id, answers)
    }
    /// Update, answer every fetch from `source` until none is left, and return the drawing.
    pub fn settle(&mut self, source: &dyn Fn(&Request) -> Vec<Ohlcv>, asked: &mut Vec<Request>) -> Output {
        let mut out = self.update();
        for _ in 0..10 {
            if out.fetch.is_empty() {
                return out;
            }
            for f in std::mem::take(&mut out.fetch) {
                asked.extend(f.requests.iter().cloned());
                self.supply(f.id, f.requests.iter().map(source).collect());
            }
            out = self.update();
        }
        panic!("the indicator kept asking");
    }
}
