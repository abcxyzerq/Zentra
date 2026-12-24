//! Port of desktop-smt.test.ts.
mod common;
use common::*;
use serde_json::{json, Value};
use zentra_indicators::smt::*;
use zentra_indicators::symbols::paired_symbol;
use zentra_indicators::*;

fn t0() -> i64 {
    utc(2026, 11, 26, 0, 0)
}
fn from_highs(start: i64, step: i64, highs: &[f64]) -> Vec<Ohlcv> {
    highs.iter().enumerate().map(|(i, &h)| bar(start + i as i64 * step, h - 50.0, h, h - 100.0, h - 50.0)).collect()
}
/// Hourly bars from highs; each low sits 100 below its high, so only the highs swing.
fn bars(highs: &[f64]) -> Vec<Ohlcv> {
    from_highs(t0(), HOUR, highs)
}
fn low_bars(lows: &[f64]) -> Vec<Ohlcv> {
    lows.iter().enumerate().map(|(i, &l)| bar(t0() + i as i64 * HOUR, l + 50.0, l + 100.0, l, l + 50.0)).collect()
}
fn ohlc(rows: &[[f64; 4]]) -> Vec<Ohlcv> {
    rows.iter().enumerate().map(|(i, &[o, h, l, c])| bar(t0() + i as i64 * HOUR, o, h, l, c)).collect()
}
fn point(index: usize, price: f64) -> Point {
    Point { index, time: t0() + index as i64 * HOUR, price }
}
fn smt(kind: Kind, from: Point, to: Point, laggard: Who, level: f64) -> Smt {
    Smt { kind, from, to, fvg: false, laggard, level, confluences: Default::default() }
}
fn find(chart: &[Ohlcv], comp: &[Ohlcv]) -> Vec<Smt> {
    find_smt(chart, comp, 2, 300, false)
}
fn ends(list: &[Smt]) -> Vec<(Kind, usize, usize)> {
    list.iter().map(|d| (d.kind, d.from.index, d.to.index)).collect()
}
const A: [f64; 9] = [1., 2., 5., 2., 1., 2., 6., 2., 1.];
const B: [f64; 9] = [1., 2., 5., 2., 1., 2., 4., 2., 1.];
const A10: [f64; 10] = [1., 2., 5., 2., 1., 2., 6., 2., 1., 1.];
const B10: [f64; 10] = [1., 2., 5., 2., 1., 2., 4., 2., 1., 1.];

#[test]
fn finds_a_bearish_smt() {
    assert_eq!(find(&bars(&A), &bars(&B)), [smt(Kind::Bearish, point(2, 5.0), point(6, 6.0), Who::Comp, 5.0)]);
    assert!(find(&bars(&A), &bars(&[1., 2., 5., 2., 1., 2., 7., 2., 1.])).is_empty());
}

#[test]
fn counts_the_other_direction_too() {
    let got = find(&bars(&[1., 2., 6., 2., 1., 2., 5., 2., 1.]), &bars(&[1., 2., 5., 2., 1., 2., 6., 2., 1.]));
    assert_eq!(ends(&got), [(Kind::Bearish, 2, 6)]);
}

#[test]
fn finds_a_bullish_smt_between_two_swing_lows() {
    let got = find(&low_bars(&[9., 8., 3., 8., 9., 8., 2., 8., 9.]), &low_bars(&[9., 8., 3., 8., 9., 8., 4., 8., 9.]));
    assert_eq!(got.iter().map(|d| (d.kind, d.from.price, d.to.price)).collect::<Vec<_>>(), [(Kind::Bullish, 3.0, 2.0)]);
}

#[test]
fn pairs_past_a_newer_swing_that_agrees() {
    let chart = bars(&[1., 2., 10., 2., 1., 2., 7., 2., 1., 2., 12., 2., 1.]);
    let comp = bars(&[1., 2., 10., 2., 1., 2., 6., 2., 1., 2., 8., 2., 1.]);
    assert_eq!(ends(&find(&chart, &comp)), [(Kind::Bearish, 2, 10)]);
}

#[test]
fn never_joins_two_swings_across_a_bar_that_pokes_through() {
    let chart = bars(&[1., 2., 5., 2., 9., 9., 2., 1., 2., 6., 2., 1.]);
    let comp = bars(&[1., 2., 20., 2., 1., 1., 2., 1., 2., 3., 2., 1.]);
    assert!(!find(&chart, &comp).iter().any(|d| d.from.index == 2 && d.to.index == 9));
}

#[test]
fn joins_two_swings_when_a_bar_between_stays_clear_of_the_line() {
    let got = find(&low_bars(&[9., 8., 3., 3.2, 9., 9., 9., 9., 8., 3.5, 8., 9.]), &low_bars(&[9., 8., 3., 3.2, 9., 9., 9., 9., 8., 2., 8., 9.]));
    assert_eq!(ends(&got), [(Kind::Bullish, 2, 9)]);
}

#[test]
fn reads_each_swing_of_the_comparison_on_its_own_bars() {
    let got = find(&bars(&[1., 2., 10., 5., 6., 9., 2., 1.]), &bars(&[1., 2., 10., 5., 12., 11., 2., 1.]));
    assert_eq!(ends(&got), [(Kind::Bearish, 2, 5)]);
}

#[test]
fn matches_by_bar_time_and_looks_only_at_the_last_bars() {
    assert!(find(&bars(&A), &bars(&B)[5..]).is_empty());
    assert!(find_smt(&bars(&A), &bars(&B), 2, 5, false).is_empty());
}

/// Hourly bars from [high, low] pairs.
fn hl(rows: &[[f64; 2]]) -> Vec<Ohlcv> {
    ohlc(&rows.iter().map(|&[h, l]| [l, h, l, h]).collect::<Vec<_>>())
}
fn gap_chart() -> Vec<Ohlcv> {
    hl(&[[10., 8.], [14., 9.], [16., 12.], [18., 15.], [17., 14.], [16., 13.], [17., 14.]])
}
fn tapping() -> Vec<Ohlcv> {
    hl(&[[10., 8.], [14., 9.], [16., 12.], [18., 15.], [17., 14.], [16., 11.], [17., 14.]])
}

#[test]
fn finds_a_bullish_fvg_smt() {
    let got = find_fvg_smt(&gap_chart(), &tapping(), 1, 300, false);
    assert_eq!(got, [Smt { fvg: true, ..smt(Kind::Bullish, point(1, 9.0), point(5, 13.0), Who::Chart, 12.0) }]);
    assert!(find_smt(&gap_chart(), &tapping(), 1, 300, false).is_empty());
}

#[test]
fn finds_nothing_when_both_neither_or_one_already_tapped() {
    assert!(find_fvg_smt(&gap_chart(), &gap_chart(), 1, 300, false).is_empty());
    assert!(find_fvg_smt(&tapping(), &tapping(), 1, 300, false).is_empty());
    let early = hl(&[[10., 8.], [14., 9.], [16., 12.], [18., 11.], [17., 14.], [16., 11.], [17., 14.]]);
    assert!(find_fvg_smt(&gap_chart(), &early, 1, 300, false).is_empty());
}

#[test]
fn drops_an_smt_once_the_comparison_trades_through() {
    let chart = bars(&[1., 2., 5., 2., 1., 2., 6., 2., 1., 1., 1.]);
    let held = bars(&[1., 2., 5., 2., 1., 2., 4., 2., 1., 1., 5.]);
    assert_eq!(without_broken(find(&chart, &held), &chart, &held).len(), 1);
    let broke = bars(&[1., 2., 5., 2., 1., 2., 4., 2., 1., 1., 5.5]);
    assert!(without_broken(find(&chart, &broke), &chart, &broke).is_empty());
}

#[test]
fn drops_an_smt_once_the_chart_trades_through_its_own_high() {
    let comp = bars(&[1., 2., 5., 2., 1., 2., 6., 2., 1., 1., 1.]);
    let chart = bars(&[1., 2., 6., 2., 1., 2., 5., 2., 1., 1., 7.]);
    let got = find(&chart, &comp);
    assert_eq!(got.iter().map(|d| (d.laggard, d.level)).collect::<Vec<_>>(), [(Who::Chart, 6.0)]);
    assert!(without_broken(got, &chart, &comp).is_empty());
}

#[test]
fn keeps_the_newest_of_the_smts_that_share_an_extreme() {
    let a = smt(Kind::Bearish, point(2, 10.0), point(6, 8.0), Who::Chart, 10.0);
    let b = smt(Kind::Bearish, point(2, 10.0), point(9, 9.0), Who::Chart, 10.0);
    let c = smt(Kind::Bearish, point(6, 8.0), point(9, 9.0), Who::Comp, 1.0);
    assert_eq!(merge_smts(&[a, b, c]), [b, c]);
}

#[test]
fn takes_the_newest_high_as_a_swing_early() {
    let chart = bars(&A[..7]);
    assert_eq!(swings(&chart, 2, true, 0, false), [2]);
    assert_eq!(swings(&chart, 2, true, 0, true), [2, 6]);
}

#[test]
fn pairs_the_usual_correlated_symbols() {
    assert_eq!(paired_symbol("NAS100").as_deref(), Some("SP500"));
    assert_eq!(paired_symbol("SP500").as_deref(), Some("NAS100"));
    assert_eq!(paired_symbol("XAUUSD.r").as_deref(), Some("XAGUSD.r"));
    assert_eq!(paired_symbol("USDJPY"), None);
}

/// Hourly bars from New York midnight of 25 November 2026 (UTC-5).
fn ny_bars(highs: &[f64]) -> Vec<Ohlcv> {
    highs.iter().enumerate().map(|(i, &h)| bar(utc(2026, 11, 25, 5, 0) + i as i64 * HOUR, h - 1.0, h, h - 2.0, h - 1.0)).collect()
}
const OPTS: SweepOptions = SweepOptions { from: 0, len: 2, tol: 0.1, intraday: true, sessions: false };

#[test]
fn names_the_previous_day_high_a_new_high_sweeps() {
    let mut highs = vec![5.0; 40];
    (highs[10], highs[36]) = (10.0, 12.0);
    assert_eq!(swept_pool(&ny_bars(&highs), 36, 12.0, true, OPTS), Some(Pool::Day));
    assert_eq!(swept_pool(&ny_bars(&highs), 36, 12.0, true, SweepOptions { intraday: false, ..OPTS }), Some(Pool::Swing));
    highs[30] = 11.0;
    assert_eq!(swept_pool(&ny_bars(&highs), 36, 12.0, true, OPTS), None);
}

#[test]
fn takes_the_london_session_and_equal_swings_as_pools() {
    let mut highs = vec![5.0; 40];
    (highs[27], highs[36]) = (9.0, 10.0);
    assert_eq!(swept_pool(&ny_bars(&highs), 36, 10.0, true, SweepOptions { intraday: false, sessions: true, ..OPTS }), Some(Pool::London));
    let mut eq = vec![5.0; 22];
    (eq[5], eq[12]) = (10.0, 10.05);
    assert_eq!(swept_pool(&ny_bars(&eq), 20, 11.0, true, SweepOptions { intraday: false, ..OPTS }), Some(Pool::Equal));
}

#[test]
fn shifts_structure_on_a_displacement_close_through_the_swing() {
    let base = [[1., 2., 0.8, 1.5], [1.5, 3., 1.2, 2.5], [2.5, 5., 2.2, 3.], [3., 3.5, 1., 1.5], [1.5, 2., 0., 1.], [1., 3., 0.5, 2.5], [2.5, 6., 2., 3.], [3., 3.5, 1., 2.5], [2.5, 2.8, 0.5, 2.]];
    let d = smt(Kind::Bearish, point(2, 5.0), point(6, 6.0), Who::Comp, 5.0);
    let with = |rows: &[[f64; 4]], extra: &[[f64; 4]]| ohlc(&[rows, extra].concat());
    let displaced = [2., 2.1, -1., -0.8];
    assert!(shifts_structure(&with(&base, &[displaced]), &d, 2, 20));
    assert!(!shifts_structure(&with(&base, &[[-0.5, 2., -1., -0.8]]), &d, 2, 20));
    assert!(!shifts_structure(&with(&base, &[displaced]), &d, 2, 2));
    assert!(!shifts_structure(&with(&base[..8], &[[2.5, 7., 0.5, 2.], displaced]), &d, 2, 20));
}

fn sine() -> Vec<f64> {
    (0..60).map(|i| 200.0 + 10.0 * (i as f64 * 1.3).sin() + i as f64).collect()
}

#[test]
fn correlates_bar_to_bar_returns() {
    let highs = sine();
    let chart = bars(&highs);
    assert!((correlation(&chart, &chart, 59, 50).unwrap() - 1.0).abs() < 1e-6);
    let mirror = bars(&highs.iter().map(|h| 600.0 - h).collect::<Vec<_>>());
    assert!(correlation(&chart, &mirror, 59, 50).unwrap() < -0.9);
    assert_eq!(correlation(&chart, &[], 59, 50), None);
}

fn conf(on: &[(Confluence, Mode)], min: usize, shortfall: f64) -> ConfluenceSettings {
    let mut modes = [Mode::Off; 10];
    for &(k, m) in on {
        modes[k as usize] = m;
    }
    ConfluenceSettings { modes, min, mss_bars: 20, corr_length: 50, corr_min: 0.7, shortfall }
}
fn got(d: &Smt, k: Confluence) -> Option<Met> {
    d.confluences[k as usize]
}

#[test]
fn scores_an_smt_and_filters_on_required_and_minimum() {
    let (chart, comp) = (bars(&A), bars(&B));
    let c = conf(&[(Confluence::Time, Mode::Score), (Confluence::Shortfall, Mode::Score)], 1, 0.0);
    let score = |c: &ConfluenceSettings, tf| score_smts(find(&chart, &comp), &chart, &comp, 2, 300, tf, c, Extra::default())[0];
    let d = score(&c, 3600);
    assert_eq!((got(&d, Confluence::Time), got(&d, Confluence::Shortfall), confluence_score(&d)), (Some(Met::No), Some(Met::Yes), (1, 2)));
    assert!(passes_confluences(&d, &c));
    assert!(!passes_confluences(&d, &ConfluenceSettings { min: 2, ..c.clone() }));
    let required = conf(&[(Confluence::Time, Mode::Required), (Confluence::Shortfall, Mode::Score)], 1, 0.0);
    assert!(!passes_confluences(&d, &required));
    assert_eq!(got(&score(&ConfluenceSettings { shortfall: 0.25, ..c.clone() }, 3600), Confluence::Shortfall), Some(Met::No));
    let daily = score(&c, 86_400);
    assert_eq!((got(&daily, Confluence::Time), got(&daily, Confluence::Shortfall)), (None, Some(Met::Yes)));
}

#[test]
fn finds_the_gap_order_block_or_breaker_a_swing_trades_into() {
    let gap = ohlc(&[[12., 13., 10., 11.], [11., 11., 7., 7.5], [7.5, 8., 6., 6.5], [6.5, 7., 5., 6.]]);
    assert_eq!(htf_array(&gap, 4, true, 9.0, 8.5), Some(Array::Fvg));
    assert_eq!(htf_array(&gap, 4, true, 7.9, 7.5), None);
    let mut closed = gap.clone();
    closed.push(bar(t0() + 4 * HOUR, 6.0, 11.0, 6.0, 10.5));
    assert_eq!(htf_array(&closed, 5, true, 9.0, 8.5), None);
    let block = ohlc(&[[9.2, 10., 9., 9.8], [9.8, 9.9, 7., 7.2], [7.2, 8., 7.1, 7.8]]);
    assert_eq!(htf_array(&block, 3, true, 9.5, 9.4), Some(Array::Ob));
    let breaker = ohlc(&[[10., 10.2, 9., 9.1], [9.1, 11., 8.4, 10.8], [10.8, 10.9, 8., 8.5], [8.5, 8.6, 7.5, 8.]]);
    assert_eq!(htf_array(&breaker, 4, true, 9.5, 9.2), Some(Array::Breaker));
}

#[test]
fn reads_premium_discount_and_bias() {
    let h = ohlc(&[[3., 4., 2., 3.], [3., 6., 3., 5.], [5., 10., 5., 6.], [6., 7., 4., 5.], [5., 6., 3., 4.], [4., 5., 2., 3.], [3., 4., 0., 2.], [2., 4., 1., 3.], [3., 5., 2., 4.], [4., 11., 4., 10.5]]);
    assert_eq!(in_premium(&h, 9, 2, true, 6.0), Some(true));
    assert_eq!(in_premium(&h, 9, 2, true, 4.0), Some(false));
    assert_eq!(in_premium(&h, 9, 2, false, 4.0), Some(true));
    assert_eq!(htf_bias(&h, 9, 2), None);
    assert_eq!(htf_bias(&h, 10, 2), Some(Kind::Bullish));
}

#[test]
fn steps_the_higher_timeframe_up_and_flips_an_opposite_symbol() {
    assert_eq!([htf_timeframe("Auto", "5"), htf_timeframe("Auto", "15"), htf_timeframe("Auto", "60"), htf_timeframe("Auto", "240"), htf_timeframe("1h", "5")], ["60", "240", "D", "W", "60"]);
    let highs: Vec<f64> = (0..40).map(|i| 100.0 + 5.0 * (i as f64).sin()).collect();
    let chart = bars(&highs);
    let mirror = bars(&highs.iter().map(|v| 300.0 - v).collect::<Vec<_>>());
    assert!(moves_opposite(&chart, &mirror));
    assert!(!moves_opposite(&chart, &chart));
    assert!(!moves_opposite(&chart, &mirror.iter().map(|b| flip_bar(*b)).collect::<Vec<_>>()));
    let f = flip_bar(bar(0, 1.0, 3.0, 0.0, 2.0));
    assert_eq!((f.open, f.high, f.low, f.close), (-1.0, -0.0, -3.0, -2.0));
}

#[test]
fn scores_the_second_symbol_and_a_fractal_smt() {
    let (chart, comp) = (bars(&A), bars(&B));
    let c = conf(&[(Confluence::Multi, Mode::Score), (Confluence::Fractal, Mode::Score)], 0, 0.0);
    let h4 = 4 * HOUR;
    let before = |hs: &[f64]| from_highs(t0() - 9 * h4, h4, hs);
    let smts = find(&chart, &comp);
    let score = |comp2: &[Ohlcv], h: &[Ohlcv], hc: &[Ohlcv]| {
        let d = score_smts(smts.clone(), &chart, &comp, 2, 300, 3600, &c, Extra { comp2, htf: Some((h4, h, hc)) })[0];
        (got(&d, Confluence::Multi), got(&d, Confluence::Fractal))
    };
    let pad = |a: &[f64]| [a, &[0.0, 0.0]].concat();
    let held = score(&bars(&[1., 2., 5., 2., 1., 2., 3., 2., 1.]), &before(&pad(&A)), &before(&pad(&B)));
    assert_eq!(held, (Some(Met::Yes), Some(Met::No)));
    let late = |hs: &[f64]| from_highs(t0() - 6 * h4 + 4 * HOUR, h4, hs);
    let r = score(&bars(&[1., 2., 5., 2., 1., 2., 7., 2., 1.]), &late(&A), &late(&B));
    assert_eq!(r, (Some(Met::No), Some(Met::Yes)));
}

fn off(extra: Value) -> Value {
    let mut v = json!({});
    for k in Confluence::ALL {
        v[format!("cf_{}", k.key())] = json!("Off");
    }
    v.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
    v
}
fn harness(chart: Vec<Ohlcv>, inputs: Value) -> Chart {
    let mut c = Chart::new("smt-divergence", chart, "60", inputs);
    c.symbol = "NAS100";
    c
}
fn draw(c: &mut Chart, comp: &[Ohlcv], asked: &mut Vec<Request>) -> Output {
    c.settle(&|_| comp.to_vec(), asked)
}
fn who(asked: &[Request]) -> Vec<String> {
    asked.iter().map(|r| format!("{}@{}", r.symbol, r.timeframe)).collect()
}
fn next_bar(c: &mut Chart) {
    let mut b = *c.bars.last().unwrap();
    b.time_ms += HOUR;
    c.bars.push(b);
}

#[test]
fn draws_the_line_and_label_against_the_paired_symbol_asked_once_per_bar() {
    let mut c = harness(bars(&A10), off(json!({})));
    let mut asked = Vec::new();
    let comp = bars(&B10);
    let out = draw(&mut c, &comp, &mut asked);
    assert_eq!(who(&asked), ["SP500@60"]);
    assert_eq!(out.lines.len(), 1);
    assert_eq!((out.lines[0].x1, out.lines[0].y1, out.lines[0].x2, out.lines[0].y2), (2.0, 5.0, 6.0, 6.0));
    let l = &out.labels[0];
    assert_eq!((l.x, l.y, l.text.as_str(), l.style), (4.0, 5.5, "SMT - SP500", LabelStyle::Down));
    assert!(l.tooltip.as_ref().unwrap().contains("Bearish 1H SMT formed"));
    assert!(l.tooltip.as_ref().unwrap().contains("Duration: 4h"));
    c.bars.last_mut().unwrap().close = 0.5;
    assert_eq!(draw(&mut c, &comp, &mut asked), out);
    assert_eq!(asked.len(), 1);
    next_bar(&mut c);
    draw(&mut c, &comp, &mut asked);
    assert_eq!(asked.len(), 2);
}

#[test]
fn reads_the_forming_candles_with_faster_detection_and_streams() {
    let comp = bars(&B[..8]);
    let slow = draw(&mut harness(bars(&A), off(json!({}))), &comp, &mut Vec::new());
    assert!(slow.lines.is_empty() && slow.stream.is_none());
    let mut fast = harness(bars(&A), off(json!({ "faster": true })));
    let out = draw(&mut fast, &comp, &mut Vec::new());
    assert_eq!(out.lines.len(), 1);
    assert_eq!(out.stream.unwrap().symbol, "SP500");
    fast.ind.stream_bar(bar(t0() + 8 * HOUR, 4.0, 5.5, 1.0, 5.0));
    assert!(fast.update().lines.is_empty());
}

#[test]
fn hides_an_smt_without_its_confluences_by_default_and_shows_the_score() {
    let defaults = default_inputs(&zentra_indicators::smt::inputs());
    for (k, v) in &defaults {
        if k.starts_with("cf_") && v.as_str() != Some("Score") {
            let want = match k.as_str() {
                "cf_min" => InputValue::Int(0),
                "cf_corr" | "cf_shortfall" => InputValue::Str("Off".into()),
                "cf_fractal" => InputValue::Str("Required".into()),
                _ => panic!("{k}"),
            };
            assert_eq!(*v, want);
        }
    }
    let comp = bars(&B10);
    assert!(draw(&mut harness(bars(&A10), json!({})), &comp, &mut Vec::new()).lines.is_empty());
    let mut scored = harness(bars(&A10), off(json!({ "cf_time": "Score", "cf_shortfall": "Score", "shortfall_atr": 0, "cf_min": 1 })));
    let out = draw(&mut scored, &comp, &mut Vec::new());
    assert_eq!(out.labels[0].text, "SMT 1/2 - SP500");
    assert!(out.labels[0].tooltip.as_ref().unwrap().contains("Confluences 1/2: clear divergence"));
}

#[test]
fn asks_the_higher_timeframe_once_per_higher_candle() {
    let mut c = harness(bars(&A10), off(json!({ "symbol2": "US30", "cf_multi": "Score", "cf_bias": "Score", "cf_fractal": "Score" })));
    let comp = bars(&B10);
    let mut asked = Vec::new();
    let out = draw(&mut c, &comp, &mut asked);
    let mut names = who(&asked);
    names.sort();
    assert_eq!(names, ["NAS100@D", "SP500@60", "SP500@D", "US30@60"]);
    let text = &out.labels[0].text;
    assert!(text.starts_with("SMT ") && text.ends_with(" - SP500") && text.contains('/'), "{text}");
    next_bar(&mut c);
    asked.clear();
    draw(&mut c, &comp, &mut asked);
    let mut names = who(&asked);
    names.sort();
    assert_eq!(names, ["SP500@60", "US30@60"]);
}

#[test]
fn compares_with_the_symbol_set_in_its_inputs() {
    let mut c = harness(bars(&A10), off(json!({ "symbol": "US30" })));
    let mut asked = Vec::new();
    let out = draw(&mut c, &[], &mut asked);
    assert_eq!(asked.iter().map(|r| r.symbol.as_str()).collect::<Vec<_>>(), ["US30"]);
    assert!(out.lines.is_empty());
}

#[test]
fn asks_again_after_a_while_when_the_terminal_had_no_bars() {
    let mut c = harness(bars(&A10), off(json!({})));
    let first = c.update().fetch.remove(0);
    c.supply(first.id, first.requests.iter().map(|_| Vec::new()).collect());
    assert!(c.update().fetch.is_empty(), "not at once");
    c.now += 10_000;
    let again = c.update().fetch.remove(0);
    c.supply(again.id, again.requests.iter().map(|_| bars(&B10)).collect());
    assert_eq!(c.update().lines.len(), 1);
    c.now += 60_000;
    assert!(c.update().fetch.is_empty(), "answered");
}
