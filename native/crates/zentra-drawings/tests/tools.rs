mod common;

use common::*;
use zentra_drawings::geometry::{dist_to_segment, inside_polygon};
use zentra_drawings::shape::{Align, text_box};
use zentra_drawings::tools::{Mark, bounds, commands, default_style, overlay, picks, volume_profile, vwap};
use zentra_drawings::{Anchor, Cache, Cmd, Drawing, Group, Kind, Pt, TOOLS, tool};
use zentra_core::{Ohlcv, PriceScaleMode};

fn expected() -> Vec<(&'static str, Group, usize)> {
    use Group::*;
    vec![
        ("trendline", Lines, 2), ("hline", Lines, 1), ("ray", Lines, 2), ("extended-line", Lines, 2), ("vline", Lines, 1), ("hray", Lines, 1),
        ("crossline", Lines, 1), ("info-line", Lines, 2), ("trend-angle", Lines, 2),
        ("parallel-channel", Channels, 3), ("disjoint-channel", Channels, 4), ("flat-channel", Channels, 3), ("regression-trend", Channels, 2),
        ("pitchfork", Pitchforks, 3), ("schiff-pitchfork", Pitchforks, 3), ("modified-schiff-pitchfork", Pitchforks, 3), ("inside-pitchfork", Pitchforks, 3),
        ("fib-retracement", Fibonacci, 2), ("fib-ext", Fibonacci, 2), ("fib-extension", Fibonacci, 3), ("fib-ratio-fan", Fibonacci, 2), ("fib-time-zones", Fibonacci, 2),
        ("fib-channel", Fibonacci, 3), ("fib-fan", Fibonacci, 2), ("fib-trend-time", Fibonacci, 3), ("fib-circles", Fibonacci, 2), ("fib-arcs", Fibonacci, 2),
        ("fib-wedge", Fibonacci, 3), ("fib-spiral", Fibonacci, 2),
        ("fvg", PriceAction, 1), ("order-block", PriceAction, 1), ("liquidity", PriceAction, 1),
        ("gann-fan", Gann, 2), ("gann-box", Gann, 2), ("gann-square", Gann, 2),
        ("dedekind", Geometry, 2), ("sonic", Geometry, 2), ("supersonic", Geometry, 2), ("golden-sonic", Geometry, 2), ("golden-supersonic", Geometry, 2),
        ("xabcd", Patterns, 5), ("abcd", Patterns, 4), ("head-shoulders", Patterns, 7),
        ("elliott-impulse", Elliott, 5), ("elliott-correction", Elliott, 3),
        ("gartley", Harmonics, 5), ("bat", Harmonics, 5), ("butterfly", Harmonics, 5), ("crab", Harmonics, 5), ("shark", Harmonics, 5), ("cypher", Harmonics, 5),
        ("position", Trading, 1), ("shortposition", Trading, 1), ("date-price-range", Trading, 2), ("magnifier", Trading, 2), ("price-range", Trading, 2), ("date-range", Trading, 2),
        ("anchored-vwap", Volume, 1), ("anchored-vp", Volume, 1), ("fixed-range-vp", Volume, 2),
        ("brush", Brushes, 2), ("highlighter", Brushes, 2),
        ("arrow-line", Arrows, 2), ("arrow-up", Arrows, 1), ("arrow-down", Arrows, 1),
        ("rect", Shapes, 2), ("ellipse", Shapes, 2), ("triangle", Shapes, 3), ("polyline", Shapes, 0), ("circle", Shapes, 2), ("rotated-rect", Shapes, 3),
        ("path", Shapes, 0), ("arc", Shapes, 3), ("curve", Shapes, 3),
        ("text", Annotations, 1), ("callout", Annotations, 2), ("note", Annotations, 1), ("price-note", Annotations, 2), ("comment", Annotations, 2),
        ("price-label", Annotations, 1), ("signpost", Annotations, 2),
        ("flag-mark", Icons, 1), ("icon", Icons, 1),
    ]
}

fn drawing(id: &str, anchors: Vec<Anchor>) -> Drawing {
    let mut d = Drawing::new(id, anchors);
    d.id = "dw-1".into();
    d.style = default_style(id);
    d
}

fn sample(id: &str) -> Vec<Anchor> {
    let t = tool(id).unwrap();
    let n = if t.points == 0 { 3 } else { t.min_anchors() };
    let prices = [100.0, 108.0, 94.0, 104.0, 96.0, 110.0, 98.0];
    (0..n).map(|i| at(60 - 9 * i as i64, prices[i])).collect()
}

/// Distance from the painted geometry, computed independently of `hit_test`.
fn distance(cmds: &[Cmd], p: Pt) -> f64 {
    let mut best = f64::INFINITY;
    for c in cmds {
        match &c.kind {
            Kind::Path { points, fill, stroke, .. } => {
                if fill.is_some() && inside_polygon(p, points) {
                    return 0.0;
                }
                let w = stroke.map_or(0.0, |s| s.width / 2.0);
                for s in points.windows(2) {
                    best = best.min(dist_to_segment(p, s[0], s[1]) - w);
                }
            }
            Kind::Text { pos, content, size, h, v, face, .. } => {
                let b = text_box(*pos, content, *size, *h, *v, *face);
                let dx = (b.x - p.x).max(p.x - b.right()).max(0.0);
                let dy = (b.y - p.y).max(p.y - b.bottom()).max(0.0);
                best = best.min(dx.hypot(dy));
            }
        }
    }
    best
}

fn assert_finite_and_clipped(id: &str, cmds: &[Cmd]) {
    for c in cmds {
        match &c.kind {
            Kind::Path { points, .. } => {
                for p in points {
                    assert!(p.finite(), "{id}: {p:?}");
                    assert!(p.x >= -5.0 && p.x <= 805.0 && p.y >= -5.0 && p.y <= 605.0, "{id}: {p:?} outside pane");
                }
            }
            Kind::Text { pos, .. } => assert!(pos.finite(), "{id}: {pos:?}"),
        }
    }
}

#[test]
fn every_tool_matches_the_reference_table() {
    let got: Vec<_> = TOOLS.iter().map(|t| (t.id, t.group, t.points)).collect();
    // In menu order. Brush and highlighter carry 2 as nominal count; positions 1.
    assert_eq!(got, expected());
}

#[test]
fn every_tool_paints_finite_hittable_commands() {
    let e = engine();
    for t in TOOLS {
        let v = view(&e);
        let cmds = commands(&drawing(t.id, sample(t.id)), &v, &Cache::default());
        assert!(!cmds.is_empty(), "{}: no commands", t.id);
        assert_finite_and_clipped(t.id, &cmds);

        let (d, cache) = (drawing(t.id, sample(t.id)), Cache::default());
        let box_ = bounds(&d, &v, &cache).unwrap_or_else(|| panic!("{}: no box", t.id)).grow(4.0);
        let mut picked = 0;
        for x in (0..800).step_by(5) {
            for y in (0..600).step_by(5) {
                let p = Pt { x: f64::from(x), y: f64::from(y) };
                if picks(&d, &v, &cache, p, 3.0, false) {
                    picked += 1;
                    // What is painted, or the box a text is counted to fill.
                    assert!(distance(&cmds, p) < 40.0 || box_.contains(p), "{}: far point {p:?} hit", t.id);
                }
            }
        }
        assert!(picked > 0, "{}: nothing to pick", t.id);
    }
}

#[test]
fn a_box_answers_inside_only_when_selected() {
    let e = engine();
    let (v, cache) = (view(&e), Cache::default());
    let d = drawing("rect", sample("rect"));
    let [a, b] = [v.point(d.anchors[0]), v.point(d.anchors[1])];
    let picked = |p, selected| picks(&d, &v, &cache, p, 3.0, selected);
    assert!(!picked(a.mid(b), false) && picked(a.mid(b), true));
    assert!(picked(Pt { x: a.x, y: (a.y + b.y) / 2.0 }, false));
}

#[test]
fn every_tool_survives_degenerate_input() {
    let linear = engine();
    let mut log = engine();
    log.price_scale_mut("main").mode = PriceScaleMode::Logarithmic;
    for t in TOOLS {
        let equal: Vec<Anchor> = sample(t.id).iter().map(|_| at(30, 100.0)).collect();
        let far: Vec<Anchor> = sample(t.id).iter().enumerate().map(|(i, a)| Anchor { time_ms: a.time_ms + (i as i64 - 1) * 5000 * HOUR, price: a.price * if i % 2 == 0 { 40.0 } else { -3.0 } }).collect();
        for e in [&linear, &log] {
            for anchors in [sample(t.id), equal.clone(), far.clone()] {
                assert_finite_and_clipped(t.id, &commands(&drawing(t.id, anchors), &view(e), &Cache::default()));
            }
        }
    }
}

fn texts(cmds: &[Cmd]) -> Vec<String> {
    cmds.iter()
        .filter_map(|c| match &c.kind {
            Kind::Text { content, .. } => Some(content.clone()),
            _ => None,
        })
        .collect()
}

fn run(id: &str, anchors: Vec<Anchor>) -> Vec<Cmd> {
    let e = engine();
    commands(&drawing(id, anchors), &view(&e), &Cache::default())
}

#[test]
fn fib_retracement_and_extension_numbers() {
    // Retracement: a1 - (a1 - a0) * level.
    let t = texts(&run("fib-retracement", vec![at(40, 100.0), at(20, 110.0)]));
    assert!(t.contains(&"0.618 (103.82)".to_string()), "{t:?}");
    assert!(t.contains(&"0.5 (105.00)".to_string()), "{t:?}");
    // Extension: a2 + (a1 - a0) * level.
    let t = texts(&run("fib-extension", vec![at(60, 100.0), at(40, 110.0), at(20, 105.0)]));
    assert!(t.contains(&"0.618 (111.18)".to_string()), "{t:?}");
    assert!(t.contains(&"1 (115.00)".to_string()), "{t:?}");
}

#[test]
fn fib_numbers_stand_beside_the_levels_on_their_lines() {
    let e = engine();
    let v = view(&e);
    for (side, ends) in [("left", Align::End), ("right", Align::Start)] {
        let mut d = Drawing::new("fib-retracement", vec![at(40, 100.0), at(20, 110.0)]);
        d.style = default_style("fib-retracement");
        d.style.extra.insert("labelSide".into(), side.into());
        let cmds = commands(&d, &v, &Cache::default());
        let (a, b) = (v.x(d.anchors[0].time_ms), v.x(d.anchors[1].time_ms));
        let edge = if side == "left" { a.min(b) - 6.0 } else { a.max(b) + 6.0 };
        let mut seen = 0;
        for c in &cmds {
            let Kind::Text { pos, h, v: vertical, content, .. } = &c.kind else { continue };
            assert!((pos.x - edge).abs() < 1e-6 && *h == ends && *vertical == Align::Center, "{side} {content}");
            let price: f64 = content.split(['(', ')']).nth(1).unwrap().parse().unwrap();
            assert!((pos.y - v.y(price)).abs() < 0.5, "{content} is on its line");
            seen += 1;
        }
        assert_eq!(seen, 7);
    }
    let (ote, reverse) = zentra_drawings::tools::retracement_set("ote");
    let on: Vec<f64> = ote.iter().filter(|l| l.visible == Some(true)).map(|l| l.value).collect();
    assert_eq!((on, reverse), (vec![0.0, 0.5, 0.62, 0.705, 0.79, 1.0, -0.27, -0.62], false));
}

#[test]
fn pitchfork_median_runs_through_the_midpoint() {
    let e = engine();
    let v = view(&e);
    let anchors = vec![at(50, 100.0), at(30, 108.0), at(20, 96.0)];
    let cmds = commands(&drawing("pitchfork", anchors.clone()), &v, &Cache::default());
    let apex = v.point(anchors[0]);
    let mid = v.point(anchors[1]).mid(v.point(anchors[2]));
    let median = cmds.iter().any(|c| match &c.kind {
        Kind::Path { points, stroke: Some(_), .. } => points[0].dist(apex) < 0.01 && dist_to_segment(mid, points[0], points[1]) < 0.01,
        _ => false,
    });
    assert!(median);
}

#[test]
fn regression_of_a_straight_line() {
    let data = bars(200).into_iter().enumerate().map(|(i, mut b)| {
        b.close = 90.0 + i as f64 * 0.1;
        b
    });
    let e = engine_with(data.collect());
    let v = view(&e);
    let cmds = commands(&drawing("regression-trend", vec![at(40, 0.0), at(10, 0.0)]), &v, &Cache::default());
    // Closes are linear, so the bands collapse onto them.
    let want = Pt { x: v.x(at(40, 0.0).time_ms), y: v.y(90.0 + 159.0 * 0.1) };
    let found = cmds.iter().any(|c| matches!(&c.kind, Kind::Path { points, stroke: Some(_), .. } if points[0].dist(want) < 0.01));
    assert!(found);
}

fn bar(low: f64, high: f64, close: f64, volume: f64) -> Ohlcv {
    Ohlcv { time_ms: 0, open: close, high, low, close, volume }
}

#[test]
fn vwap_and_volume_profile_numbers() {
    let out = vwap(&[bar(100.0, 100.0, 100.0, 1.0), bar(104.0, 104.0, 104.0, 3.0)]);
    assert_eq!(out[2], 103.0);
    assert!((out[3] - 3f64.sqrt()).abs() < 1e-9);

    let p = volume_profile(&[bar(0.0, 10.0, 5.0, 10.0), bar(5.0, 10.0, 7.0, 10.0)], 2).unwrap();
    assert_eq!(p.up, vec![5.0, 15.0]);
    assert_eq!((p.poc, p.va_from, p.va_to), (1, 1, 1));
}

#[test]
fn position_ratio_and_date_price_range_numbers() {
    let mut d = drawing("position", vec![at(40, 100.0), at(10, 95.0), at(10, 115.0)]);
    d.style.always_show_stats = Some(true);
    let e = engine();
    let t = texts(&overlay(&d, &view(&e), &Cache::default(), Mark::No));
    assert!(t.iter().any(|line| line.contains("Risk/reward ratio: 3")), "{t:?}");
    let t = texts(&run("date-price-range", vec![at(10, 100.0), at(0, 105.0)]));
    assert_eq!(t, ["+5.00 (+5.00%)", "10 bars, 10h"]);
}
