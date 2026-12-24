//! Speed targets for a release build with 50,000 bars.
mod common;

use std::time::Instant;

use common::*;
use zentra_drawings::tools::default_style;
use zentra_drawings::{Anchor, Controller, Drawing, Input, Mods, Pt, tool};

#[test]
fn pointer_moves_and_command_building_stay_fast() {
    let mut e = engine_with(bars(50_000));
    e.time_scale.bar_spacing = 6.0;
    let mut c = Controller::default();
    let time = |back: i64| T0 + (49_999 - back) * HOUR;
    c.manager.add(Drawing::new("anchored-vwap", vec![Anchor { time_ms: T0, price: 100.0 }]), None).unwrap();
    for i in 0..100 {
        let p = 90.0 + f64::from(i) * 0.2;
        let a = Anchor { time_ms: time(120 - i64::from(i % 40)), price: p };
        let b = Anchor { time_ms: time(20), price: p + 3.0 };
        c.manager.add(Drawing::new("trendline", vec![a, b]), None).unwrap();
    }
    let chart = chart(&e);
    let build = |c: &Controller| c.manager.all().iter().map(|d| c.commands(&chart, d).len()).sum::<usize>();
    assert!(build(&c) > 100);

    let runs = 200;
    let start = Instant::now();
    for i in 0..runs {
        let pos = Pt { x: f64::from(i * 4 % 800), y: 20.0 };
        c.handle(&chart, Input::Move { pos, mods: Mods::default(), pressed: false });
    }
    let move_ms = start.elapsed().as_secs_f64() * 1000.0 / f64::from(runs);
    let start = Instant::now();
    for _ in 0..runs {
        std::hint::black_box(build(&c));
    }
    let build_ms = start.elapsed().as_secs_f64() * 1000.0 / f64::from(runs);
    println!("pointer move {move_ms:.3} ms, commands {build_ms:.3} ms");
    if !cfg!(debug_assertions) {
        assert!(move_ms < 2.0 && build_ms < 4.0);
    }
}

#[test]
fn two_hundred_of_each_new_tool_stay_fast() {
    let mut e = engine_with(bars(50_000));
    e.time_scale.bar_spacing = 6.0;
    let chart = chart(&e);
    let time = |back: i64| T0 + (49_999 - back) * HOUR;
    let tools = [
        "fib-ext", "fib-ratio-fan", "fib-trend-time", "order-block", "liquidity", "dedekind", "sonic", "supersonic", "golden-sonic",
        "golden-supersonic", "abcd", "gartley", "bat", "butterfly", "crab", "shark", "cypher", "magnifier", "anchored-vp", "path", "note",
        "price-note", "signpost", "icon",
    ];
    let mut slow = Vec::new();
    for id in tools {
        let t = tool(id).unwrap();
        let n = if t.points == 0 { 7 } else { t.points };
        let mut c = Controller::default();
        for i in 0..200i64 {
            let anchors = (0..n as i64)
                .map(|k| Anchor { time_ms: time(120 - i % 40 - k * 9), price: 92.0 + (i % 20) as f64 * 0.2 + if k % 2 == 0 { 0.0 } else { 12.0 } })
                .collect();
            let mut d = Drawing::new(id, anchors);
            d.style = default_style(id);
            c.manager.add(d, None).unwrap();
        }
        c.cache.set_finer("15", bars(5000).into_iter().map(|mut b| { b.time_ms = time(1250) + (b.time_ms - T0) / 4; b }).collect());
        let build = |c: &Controller| c.manager.all().iter().map(|d| c.commands(&chart, d).len()).sum::<usize>();
        assert!(build(&c) >= 200, "{id}");
        let start = Instant::now();
        for _ in 0..10 {
            std::hint::black_box(build(&c));
        }
        let build_ms = start.elapsed().as_secs_f64() * 100.0;
        let start = Instant::now();
        for i in 0..50 {
            let pos = Pt { x: f64::from(i * 16 % 800), y: 20.0 };
            c.handle(&chart, Input::Move { pos, mods: Mods::default(), pressed: false });
        }
        let move_ms = start.elapsed().as_secs_f64() * 20.0;
        println!("{id}: commands {build_ms:.3} ms, move {move_ms:.3} ms");
        if build_ms >= 4.0 || move_ms >= 2.0 {
            slow.push((id, build_ms, move_ms));
        }
    }
    if !cfg!(debug_assertions) {
        assert!(slow.is_empty(), "{slow:?}");
    }
}
