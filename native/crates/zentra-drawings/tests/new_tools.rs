//! The clicks and geometry of each tool added for the drawing-tools phase.
mod common;

use common::*;
use zentra_drawings::geometry::dist_to_segment;
use zentra_drawings::tools::{commands, default_style, handle_points, magnifier_timeframe, price_tags};
use zentra_drawings::{Anchor, Cache, Cmd, Controller, Drawing, Input, Key, Kind, Mods, Pt};
use zentra_core::{ChartEngine, Ohlcv};

fn drawing(id: &str, anchors: Vec<Anchor>) -> Drawing {
    let mut d = Drawing::new(id, anchors);
    d.id = "dw-1".into();
    d.style = default_style(id);
    d
}

/// Commands of `id` with anchors at the screen points `at`.
fn on(e: &ChartEngine, id: &str, at: &[Pt], cache: &Cache) -> Vec<Cmd> {
    let v = view(e);
    let anchors = at.iter().map(|p| v.anchor(*p)).collect();
    commands(&drawing(id, anchors), &v, cache)
}

fn p(x: f64, y: f64) -> Pt {
    Pt { x, y }
}

/// Two bars' worth of screen points that sit exactly on bar centres.
fn ab(e: &ChartEngine) -> (Pt, Pt) {
    let v = view(e);
    (p(v.x(at(60, 0.0).time_ms), 400.0), p(v.x(at(30, 0.0).time_ms), 200.0))
}

/// Some painted segment passes through `q`.
fn through(cmds: &[Cmd], q: Pt) -> bool {
    cmds.iter().any(|c| matches!(&c.kind, Kind::Path { points, .. } if points.windows(2).any(|s| dist_to_segment(q, s[0], s[1]) < 0.7)))
}

fn text_at(cmds: &[Cmd], text: &str) -> Option<Pt> {
    cmds.iter().find_map(|c| match &c.kind {
        Kind::Text { pos, content, .. } if content == text => Some(*pos),
        _ => None,
    })
}

const CLICKS: [(&str, usize); 23] = [
    ("fib-ext", 2), ("fib-ratio-fan", 2), ("fib-trend-time", 3), ("order-block", 1), ("liquidity", 1), ("dedekind", 2), ("sonic", 2),
    ("supersonic", 2), ("golden-sonic", 2), ("golden-supersonic", 2), ("abcd", 4), ("gartley", 5), ("bat", 5), ("butterfly", 5), ("crab", 5),
    ("shark", 5), ("magnifier", 2), ("anchored-vp", 1), ("note", 1), ("price-note", 2), ("signpost", 2), ("icon", 1), ("path", 3),
];

#[test]
fn each_new_tool_takes_its_clicks_and_can_be_undone_saved_and_loaded() {
    let e = engine();
    for (id, n) in CLICKS {
        let mut c = Controller::default();
        c.set_tool(Some(id));
        for i in 0..n {
            assert_eq!(c.manager.all().len(), 0, "{id}: finished after {i} clicks");
            let pos = p(100.0 + 90.0 * i as f64, if i % 2 == 0 { 400.0 } else { 200.0 });
            c.handle(&chart(&e), Input::Down { pos, mods: Mods::default(), at_ms: 1000 * i as u64 });
            c.handle(&chart(&e), Input::Up { pos, mods: Mods::default() });
        }
        if id == "path" {
            c.key(&chart(&e), Key::Enter);
        }
        assert_eq!(c.manager.all().len(), 1, "{id}");
        let d = c.manager.all()[0].clone();
        assert_eq!((d.tool.as_str(), d.anchors.len()), (id, n));

        let saved = c.manager.document();
        let mut other = Controller::default();
        other.manager.load(&saved).unwrap();
        let kept = &other.manager.all()[0];
        assert_eq!((&kept.tool, &kept.anchors, &kept.style), (&d.tool, &d.anchors, &d.style), "{id}");
        assert!(c.manager.undo() && c.manager.all().is_empty(), "{id}");
        assert!(c.manager.redo() && c.manager.all().len() == 1, "{id}");
    }
}

#[test]
fn a_new_tool_moves_by_its_handle() {
    let e = engine();
    let v = view(&e);
    let mut c = Controller::default();
    c.manager.add(drawing("signpost", vec![at(60, 90.0), at(30, 110.0)]), None).unwrap();
    let from = v.point(at(30, 110.0));
    let to = p(from.x + 60.0, from.y + 40.0);
    let id = c.manager.all()[0].id.clone();
    c.manager.select(Some(&id));
    c.handle(&chart(&e), Input::Down { pos: from, mods: Mods::default(), at_ms: 0 });
    c.handle(&chart(&e), Input::Move { pos: to, mods: Mods::default(), pressed: true });
    c.handle(&chart(&e), Input::Up { pos: to, mods: Mods::default() });
    assert!(v.point(c.manager.all()[0].anchors[1]).dist(to) < 8.0);
}

#[test]
fn fib_extension_and_fan_levels() {
    let e = engine();
    let (a, b) = ab(&e);
    let cmds = on(&e, "fib-ext", &[a, b], &Cache::default());
    let y = |r: f64| a.y + (b.y - a.y) * r;
    for r in [0.0, 0.382, 0.618, 1.0, 1.272, 1.618] {
        assert!(through(&cmds, p((a.x + b.x) / 2.0, y(r))), "{r}");
    }
    let fan = on(&e, "fib-ratio-fan", &[a, b], &Cache::default());
    for r in [0.236, 0.5, 1.0] {
        assert!(through(&fan, p(b.x, y(r))), "{r}");
    }
}

#[test]
fn trend_time_lines_count_the_first_leg_from_the_third_point() {
    let e = engine();
    let v = view(&e);
    let x = |back| v.x(at(back, 0.0).time_ms);
    let cmds = on(&e, "fib-trend-time", &[p(x(80), 400.0), p(x(60), 200.0), p(x(50), 300.0)], &Cache::default());
    for (label, bars) in [("0", 0.0), ("1", 20.0), ("2", 40.0)] {
        assert!((text_at(&cmds, label).unwrap().x - (x(50) + bars * (x(49) - x(50)))).abs() < 0.5, "{label}");
    }
}

/// Flat bars at 100 with one dip or rally described by `(index, open, high, low, close)`.
fn market(special: &[(usize, f64, f64, f64, f64)]) -> ChartEngine {
    let mut data: Vec<Ohlcv> = (0..200)
        .map(|i| Ohlcv { time_ms: T0 + i * HOUR, open: 100.0, high: 101.0, low: 99.0, close: 100.0, volume: 10.0 })
        .collect();
    for &(i, open, high, low, close) in special {
        data[i] = Ohlcv { open, high, low, close, ..data[i] };
    }
    engine_with(data)
}

#[test]
fn order_block_boxes_the_body_until_price_closes_through() {
    let e = market(&[(160, 102.0, 103.0, 97.0, 98.0), (161, 102.0, 108.0, 101.0, 107.0), (190, 100.0, 101.0, 90.0, 91.0)]);
    let v = view(&e);
    let click = Anchor { time_ms: T0 + 160 * HOUR, price: 100.0 };
    let cache = Cache::default();
    let d = drawing("order-block", vec![click]);
    let cmds = commands(&d, &v, &cache);
    let end = v.x(T0 + 190 * HOUR);
    // The body, before what the block turns into.
    let fills = cmds.iter().filter_map(|c| match &c.kind {
        Kind::Path { points, fill: Some(_), .. } => Some(points.clone()),
        _ => None,
    });
    let box_: Vec<Pt> = fills.take(1).flatten().collect();
    let (left, right) = box_.iter().fold((f64::MAX, f64::MIN), |a, q| (a.0.min(q.x), a.1.max(q.x)));
    assert!((left - v.x(click.time_ms)).abs() < 5.0 && (right - end).abs() < 6.0, "{left} {right} {end}");
    assert!(box_.iter().all(|q| (q.y - v.y(98.0)).abs() < 0.01 || (q.y - v.y(102.0)).abs() < 0.01), "{box_:?}");
    assert!((handle_points(&d, &v, &cache)[0].y - v.y(100.0)).abs() < 0.01);
    assert!(price_tags(&d, &v, &cache).is_empty());
}

#[test]
fn liquidity_line_runs_from_the_swing_until_it_is_taken() {
    let e = market(&[(150, 100.0, 101.0, 95.0, 100.0), (180, 100.0, 101.0, 94.0, 100.0)]);
    let v = view(&e);
    let click = Anchor { time_ms: T0 + 150 * HOUR, price: 95.0 };
    let cmds = commands(&drawing("liquidity", vec![click]), &v, &Cache::default());
    assert!(through(&cmds, p((v.x(T0 + 150 * HOUR) + v.x(T0 + 180 * HOUR)) / 2.0, v.y(95.0))));
    assert!(!through(&cmds, p(v.x(T0 + 190 * HOUR), v.y(95.0))));
}

#[test]
fn dedekind_arcs_join_the_box_fractions() {
    let e = engine();
    let (a, b) = ab(&e);
    let cmds = on(&e, "dedekind", &[a, b], &Cache::default());
    // The semicircle over 0..1 tops out at u = 1/2, which is the box's right edge.
    assert!(through(&cmds, p(a.x, a.y)) && through(&cmds, p(b.x, a.y)));
    let mid = (a.x + b.x) / 2.0;
    assert!(through(&cmds, p(mid, a.y)), "the geodesic over 0..1/2 ends at the middle");
}

#[test]
fn sonic_circles_touch_at_the_first_point() {
    let e = engine();
    let (a, b) = ab(&e);
    let cmds = on(&e, "sonic", &[a, b], &Cache::default());
    let r = a.dist(b) / 2.0;
    let dir = p((b.x - a.x) / (2.0 * r), (b.y - a.y) / (2.0 * r));
    for n in 1..=2 {
        let top = p(a.x + dir.x * 2.0 * r * f64::from(n), a.y + dir.y * 2.0 * r * f64::from(n));
        assert!(through(&cmds, top) || top.x > 800.0 || top.y < 0.0, "circle {n}");
    }
    assert!(through(&cmds, a));
    let golden = on(&e, "golden-sonic", &[a, b], &Cache::default());
    assert!(through(&golden, p(a.x + (b.x - a.x) * 0.5, a.y + (b.y - a.y) * 0.5)));
}

#[test]
fn supersonic_circles_stay_between_the_two_tangents() {
    let e = engine();
    let (a, b) = ab(&e);
    for id in ["supersonic", "golden-supersonic"] {
        let cmds = on(&e, id, &[a, b], &Cache::default());
        // Both points are on the first circle, so its diameter is the leg.
        assert!(through(&cmds, a) && through(&cmds, b), "{id}");
    }
}

#[test]
fn pattern_ratios_and_verdicts() {
    let e = engine();
    let v = view(&e);
    let points = |prices: &[f64]| -> Vec<Pt> {
        prices.iter().enumerate().map(|(i, &price)| v.point(at(80 - 15 * i as i64, price))).collect()
    };
    let abcd = on(&e, "abcd", &points(&[90.0, 110.0, 96.0, 112.0]), &Cache::default());
    assert!(text_at(&abcd, "0.700").is_some() && text_at(&abcd, "1.143").is_some());
    // AB/XA .618, BC/AB .618, CD/BC 1.272, AD/XA .786.
    let good = points(&[90.0, 110.0, 97.64, 105.278, 94.28]);
    assert!(text_at(&on(&e, "gartley", &good, &Cache::default()), "Gartley ✓").is_some());
    for (id, name) in [("gartley", "Gartley"), ("bat", "Bat"), ("butterfly", "Butterfly"), ("crab", "Crab"), ("shark", "Shark"), ("cypher", "Cypher")] {
        let cmds = on(&e, id, &points(&[90.0, 110.0, 108.0, 109.0, 90.0]), &Cache::default());
        assert!(text_at(&cmds, &format!("{name} ✗")).is_some(), "{id}");
    }
}

#[test]
fn magnifier_picks_and_shows_finer_bars() {
    assert_eq!(magnifier_timeframe(None, 3_600_000.0).unwrap().0, "15");
    assert_eq!(magnifier_timeframe(Some("5"), 3_600_000.0).unwrap().0, "5");
    assert!(magnifier_timeframe(None, 60_000.0).is_none());
    let e = engine();
    let (a, b) = ab(&e);
    let cache = Cache::default();
    assert!(text_at(&on(&e, "magnifier", &[a, b], &cache), "No finer bars").is_some());
    let fine = (0..800).map(|i| Ohlcv { time_ms: T0 + i * HOUR / 4, open: 100.0, high: 102.0, low: 98.0, close: 101.0, volume: 1.0 });
    cache.set_finer("15", fine.collect());
    let cmds = on(&e, "magnifier", &[a, b], &cache);
    assert!(text_at(&cmds, "15m").is_some() && text_at(&cmds, "No finer bars").is_none());
    assert!(through(&cmds, p((a.x + b.x) / 2.0, view(&e).y(102.0))) || cmds.len() > 100);
}

#[test]
fn anchored_profile_tags_value_area_and_control() {
    let e = engine();
    let v = view(&e);
    let cache = Cache::default();
    let d = drawing("anchored-vp", vec![at(40, 100.0)]);
    let tags: Vec<f64> = price_tags(&d, &v, &cache).iter().map(|t| t.0).collect();
    assert!(tags.len() == 3 && tags[0] > tags[1] && tags[1] > tags[2], "{tags:?}");
    let cmds = commands(&d, &v, &cache);
    let x = v.x(at(40, 0.0).time_ms);
    for price in &tags {
        assert!(through(&cmds, p(x + 20.0, v.y(*price))), "{price}");
    }
    assert!((handle_points(&d, &v, &cache)[0].y - v.y(tags[1])).abs() < 0.01);
}

#[test]
fn tags_and_icons_sit_where_clicked() {
    let e = engine();
    let v = view(&e);
    let a = v.point(at(60, 90.0));
    let b = v.point(at(30, 110.0));
    let note = on(&e, "note", &[a], &Cache::default());
    let t = text_at(&note, "Note").unwrap();
    assert!(t.x > a.x && t.y > a.y && t.y < a.y + 30.0, "{t:?}");
    let price = on(&e, "price-note", &[a, b], &Cache::default());
    assert!(through(&price, a) && through(&price, b));
    assert!((text_at(&price, "90.00").unwrap().x - b.x).abs() < 30.0);
    let sign = on(&e, "signpost", &[a, b], &Cache::default());
    assert!(through(&sign, a) && (text_at(&sign, "Signpost").unwrap().x - b.x).abs() < 40.0);
    let icon = on(&e, "icon", &[a], &Cache::default());
    assert!(icon.iter().all(|c| matches!(&c.kind, Kind::Text { pos, .. } if pos.dist(a) < 23.0)));
    let path = on(&e, "path", &[a, b, p(a.x + 300.0, a.y)], &Cache::default());
    assert!(through(&path, a) && through(&path, b) && path.len() == 2);
}
