use zentra_core::{Ohlcv, SymbolInfo, timeframe_to_ms};

/// Preset symbol specification used when MT5 is offline or as initial fallback.
#[derive(Debug, Clone)]
pub struct DemoSymbolSpec {
    pub ticker: &'static str,
    pub description: &'static str,
    pub digits: u32,
    pub base_price: f64,
    pub volatility: f64,
    pub seed: u64,
}

pub const DEMO_SYMBOLS: &[DemoSymbolSpec] = &[
    DemoSymbolSpec {
        ticker: "EURUSD",
        description: "Euro vs US Dollar",
        digits: 5,
        base_price: 1.08450,
        volatility: 0.0014,
        seed: 0xE041_5001,
    },
    DemoSymbolSpec {
        ticker: "GBPUSD",
        description: "British Pound vs US Dollar",
        digits: 5,
        base_price: 1.26820,
        volatility: 0.0018,
        seed: 0x6B90_5002,
    },
    DemoSymbolSpec {
        ticker: "XAUUSD",
        description: "Gold Spot vs US Dollar",
        digits: 2,
        base_price: 2345.50,
        volatility: 6.20,
        seed: 0xA010_5003,
    },
    DemoSymbolSpec {
        ticker: "USDJPY",
        description: "US Dollar vs Japanese Yen",
        digits: 3,
        base_price: 154.820,
        volatility: 0.24,
        seed: 0x05D1_5004,
    },
    DemoSymbolSpec {
        ticker: "BTCUSD",
        description: "Bitcoin vs US Dollar",
        digits: 2,
        base_price: 67_420.00,
        volatility: 480.0,
        seed: 0xB7C0_5005,
    },
];

pub fn find_demo_spec(ticker: &str) -> Option<&'static DemoSymbolSpec> {
    DEMO_SYMBOLS
        .iter()
        .find(|s| s.ticker.eq_ignore_ascii_case(ticker))
}

pub fn demo_symbol_info(ticker: &str) -> SymbolInfo {
    let spec = &crate::state::reference::fixture()["spec"][ticker];
    if crate::state::reference::is_custom() && spec.is_object() {
        return SymbolInfo {
            ticker: ticker.to_string(),
            description: None,
            exchange: Some("MT5".to_string()),
            price_precision: spec["digits"].as_u64().map_or(2, |d| d as u32),
            tick_size: spec["tickSize"].as_f64().unwrap_or(0.01),
        };
    }
    if let Some(spec) = find_demo_spec(ticker) {
        SymbolInfo {
            ticker: spec.ticker.to_string(),
            description: Some(spec.description.to_string()),
            exchange: Some("DEMO".to_string()),
            price_precision: spec.digits,
            tick_size: 10f64.powi(-(spec.digits as i32)),
        }
    } else {
        SymbolInfo {
            ticker: ticker.to_uppercase(),
            description: Some("Synthetic Market".to_string()),
            exchange: Some("DEMO".to_string()),
            price_precision: 5,
            tick_size: 0.00001,
        }
    }
}

/// Deterministic xorshift64 PRNG so charts render identically on every launch and test run.
#[derive(Clone, Copy)]
struct Rng(u64);

impl Rng {
    fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }

    /// Returns a value uniformly distributed in `[-1.0, 1.0)`.
    fn next_signed(&mut self) -> f64 {
        let unit = (self.next_u64() >> 11) as f64 / ((1u64 << 53) as f64);
        unit * 2.0 - 1.0
    }

    /// Returns a value uniformly distributed in `[0.0, 1.0)`.
    fn next_unit(&mut self) -> f64 {
        (self.next_u64() >> 11) as f64 / ((1u64 << 53) as f64)
    }
}

/// Generates `count` deterministic, realistic OHLCV bars for `ticker` and `timeframe`.
pub fn generate_demo_bars(ticker: &str, timeframe: &str, count: usize) -> Vec<Ohlcv> {
    let spec = find_demo_spec(ticker).unwrap_or(&DEMO_SYMBOLS[0]);
    let step_ms = timeframe_to_ms(timeframe).max(60_000);
    let anchor_end_ms: i64 = 1_740_000_000_000;
    let start_ms = anchor_end_ms - (count as i64) * step_ms;

    // Mix timeframe step into seed so switching timeframes yields distinct candles.
    let mut rng = Rng(spec.seed ^ (step_ms as u64).rotate_left(17));
    let factor = 10f64.powi(spec.digits as i32);
    let round_p = |p: f64| (p * factor).round() / factor;

    let mut bars = Vec::with_capacity(count);
    let mut price = spec.base_price;
    let tf_scale = (step_ms as f64 / 3_600_000.0).sqrt().clamp(0.25, 3.0);
    let vol = spec.volatility * tf_scale;

    for i in 0..count {
        let open = price;
        let trend = (i as f64 * 0.08).sin() * vol * 0.25;
        let delta = trend + rng.next_signed() * vol;
        let close = (open + delta).max(spec.base_price * 0.2);

        let body_hi = open.max(close);
        let body_lo = open.min(close);
        let upper_wick = rng.next_unit() * vol * 0.75;
        let lower_wick = rng.next_unit() * vol * 0.75;
        let high = body_hi + upper_wick;
        let low = (body_lo - lower_wick).max(spec.base_price * 0.15);

        let volume = ((80.0 + rng.next_unit() * 420.0) * (1.0 + (delta.abs() / vol).min(2.5)))
            .round();

        bars.push(Ohlcv {
            time_ms: start_ms + (i as i64) * step_ms,
            open: round_p(open),
            high: round_p(high),
            low: round_p(low),
            close: round_p(close),
            volume,
        });

        price = close;
    }

    bars
}
