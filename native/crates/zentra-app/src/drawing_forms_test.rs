//! Every tool's dialog against what today's app lists (`reference/ui/drawing-controls`).

use serde_json::{Value, json};
use zentra_core::{ChartEngine, Ohlcv, SymbolInfo};
use zentra_drawings::tools::{Mark, commands, default_style, handle_points, overlay, price_tags};
use zentra_drawings::{Anchor, Cache, Chart, Drawing, DrawingStyle, PaneRect, Rect};

use crate::state::drawing_app::{Tab, rows, set_style, set_tool_style};

const FORMS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../reference/ui/drawing-controls/tools");

fn tool_of(form: &str) -> &str {
    match form {
        "abcd-pattern" => "abcd",
        "anchored-volume-profile" => "anchored-vp",
        "arrow-mark-down" => "arrow-down",
        "arrow-mark-up" => "arrow-up",
        "arrow" => "arrow-line",
        "cross-line" => "crossline",
        "dedekind-tessellation" => "dedekind",
        "elliott-correction-wave-abc" => "elliott-correction",
        "elliott-impulse-wave-1-5" => "elliott-impulse",
        "fair-value-gap" => "fvg",
        "fib-extension" => "fib-ext",
        "fib-fan" => "fib-ratio-fan",
        "fib-speed-resistance-arcs" => "fib-arcs",
        "fib-speed-resistance-fan" => "fib-fan",
        "fixed-range-volume-profile" => "fixed-range-vp",
        "flag" => "flag-mark",
        "flat-top-bottom" => "flat-channel",
        "horizontal-line" => "hline",
        "horizontal-ray" => "hray",
        "linear-regression" => "regression-trend",
        "long-position" => "position",
        "rectangle" => "rect",
        "rotated-rectangle" => "rotated-rect",
        "short-position" => "shortposition",
        "trend-based-fib-extension" => "fib-extension",
        "trend-based-fib-time" => "fib-trend-time",
        "trend-line" => "trendline",
        "vertical-line" => "vline",
        "xabcd-pattern" => "xabcd",
        same => same,
    }
}

/// Tools whose list differs on purpose: `(form, tab, why)`.
const EXCEPTIONS: &[(&str, &str, &str)] = &[];

/// One dialog of a form: its tab names and its rows, written as `rows::describe` writes them.
fn read(section: &str) -> (Vec<String>, Vec<String>) {
    let (mut tabs, mut out, mut levels) = (Vec::new(), Vec::new(), Vec::new());
    let mut checked: Option<bool> = None;
    for line in section.lines().skip(1) {
        let cells: Vec<&str> = line.split('|').map(str::trim).collect();
        let [x, y, _, kind, label, ..] = cells[..] else { continue };
        let (x, y): (f64, f64) = (x.parse().unwrap_or(0.0), y.parse().unwrap_or(0.0));
        let value = cells.iter().skip(5).find_map(|c| c.strip_prefix('='));
        let state = cells.iter().find_map(|c| c.strip_prefix("checked="));
        match kind {
            "tab" => tabs.push(label.to_string()),
            "input:checkbox" => checked = state.map(|s| s == "true"),
            "div" if y > 80.0 && !label.is_empty() => out.push(label.to_string()),
            "span" if ["Template", "Cancel", "OK"].contains(&label) => {}
            "span" if x == 130.0 || x == 134.0 || (x > 55.0 && x < 70.0 && kind == "span" && checked.is_none()) => out.push(format!(">{label}")),
            "span" => match checked.take() {
                Some(on) => out.push(format!("{label}={on}")),
                None => out.push(label.to_string()),
            },
            k if k.starts_with("spinbutton") => {
                let v = value.unwrap_or_default();
                if label.starts_with("Level ") {
                    let on = checked.take().unwrap_or(false);
                    levels.push(format!("{}{v}", if on { '+' } else { '-' }));
                } else if !(v.len() > 5 && v.contains('.')) {
                    // Prices depend on where the position was drawn.
                    out.push(v.to_string());
                }
            }
            _ => {}
        }
        // A checkbox at the right of its label: the label came first.
        if kind == "input:checkbox" && x > 300.0
            && let (Some(on), Some(last)) = (checked.take(), out.last_mut())
        {
            *last = format!("{last}={on}");
        }
    }
    if !levels.is_empty() {
        out.retain(|l| !l.starts_with("LEVELS"));
        out.push(format!("LEVELS {}", levels.join(",")));
    }
    (tabs, normal(out))
}

/// Select values without their mark, and the level grid last.
fn normal(mut list: Vec<String>) -> Vec<String> {
    for line in &mut list {
        if let Some(value) = line.strip_prefix('>') {
            *line = value.to_string();
        }
    }
    list.sort_by_key(|l| l.starts_with("LEVELS"));
    list
}

#[test]
fn every_dialog_lists_what_the_reference_lists() {
    let mut names: Vec<String> = std::fs::read_dir(FORMS)
        .unwrap()
        .filter_map(|e| e.unwrap().file_name().to_str()?.strip_suffix(".form.txt").map(str::to_string))
        .collect();
    names.sort();
    assert_eq!(names.len(), 81);
    let mut wrong = Vec::new();
    for name in &names {
        let id = tool_of(name);
        let tool = zentra_drawings::tool(id).unwrap_or_else(|| panic!("no tool {id}"));
        let mut d = Drawing::new(id, vec![Anchor { time_ms: 0.0 as _, price: 1.0 }; tool.points.max(2)]);
        d.style = default_style(id);
        let text = std::fs::read_to_string(format!("{FORMS}/{name}.form.txt")).unwrap();
        for section in text.split("\n## ").map(|s| s.trim_start_matches("## ")) {
            let tab = section.split(" dialog").next().unwrap_or_default();
            let (tabs, mut want) = read(section);
            if rows::is_position(id) {
                // The distances depend on where it was drawn, too.
                want.iter_mut().filter(|v| *v == "300").for_each(|v| *v = "0".into());
            }
            let rows = match tab {
                "Style" => rows::style_rows(tool),
                "Inputs" => rows::input_rows(id),
                _ => continue,
            };
            let ours: Vec<&str> = rows::tabs(id).into_iter().map(|t| match t {
                Tab::Inputs => "Inputs",
                Tab::Style => "Style",
                Tab::Text => "Text",
                Tab::Coordinates => "Coordinates",
                Tab::Visibility => "Visibility",
            }).collect();
            let got = normal(rows::describe(&d, &rows));
            let excused = EXCEPTIONS.iter().any(|e| e.0 == name && e.1 == tab);
            if !excused && (tabs != ours || want != got) {
                wrong.push(format!("{name} [{tab}]\n  tabs {tabs:?} / {ours:?}\n  want {want:?}\n  got  {got:?}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{} differ:\n{}", wrong.len(), wrong.join("\n"));
}

/// Bars that swing, with gaps and spikes, so that the tools that look for patterns find them.
fn market() -> ChartEngine {
    let bars = (0..200i64)
        .map(|i| {
            let p = 100.0 + (i as f64 * 0.2).sin() * 5.0 + if i >= 100 { 6.0 } else { 0.0 } - if i >= 170 { 14.0 } else { 0.0 };
            let up = if i % 3 == 0 { -0.5 } else { 0.5 };
            Ohlcv { time_ms: T0 + i * HOUR, open: p, high: p + 1.0, low: p - 1.0, close: p + up, volume: 10.0 + (i % 7) as f64 }
        })
        .collect();
    let symbol = SymbolInfo { ticker: "TEST".into(), description: None, exchange: None, price_precision: 2, tick_size: 0.01 };
    let mut engine = ChartEngine::new(symbol, "60");
    engine.set_bars(bars);
    engine.auto_fit_scales(800.0, 600.0);
    let scale = engine.price_scale_mut("main");
    scale.auto_scale = false;
    scale.min = 70.0;
    scale.max = 130.0;
    engine.time_scale.bar_spacing = 3.5;
    engine
}

const T0: i64 = 1_700_000_000_000;
const HOUR: i64 = 3_600_000;

fn painted(engine: &ChartEngine, d: &Drawing) -> String {
    let chart = Chart { engine, panes: vec![PaneRect { id: "main".into(), rect: Rect { x: 0.0, y: 0.0, w: 800.0, h: 600.0 } }] };
    let view = chart.view("main").unwrap();
    let cache = Cache::default();
    // The magnifier's finer bars.
    let finer: Vec<Ohlcv> = engine.series.bars().iter().flat_map(|b| (0..4).map(|i| Ohlcv { time_ms: b.time_ms + i * HOUR / 4, ..*b })).collect();
    for timeframe in ["1", "3", "5", "15", "30"] {
        cache.set_finer(timeframe, finer.clone());
    }
    let over = overlay(d, &view, &cache, Mark::No);
    format!("{:?}{over:?}{:?}{:?}", commands(d, &view, &cache), price_tags(d, &view, &cache), handle_points(d, &view, &cache))
}

/// Today's app saved one untouched drawing of each tool; a new one here looks the same.
#[test]
fn a_new_drawing_looks_like_todays() {
    let files = serde_json::from_str(include_str!("../../../../reference/old-data/every-tool.json")).unwrap();
    let out = crate::state::old_data::convert(&files);
    let saved = out.files.iter().find(|f| f.0.starts_with("native-drawings-")).unwrap().1;
    let mut manager = zentra_drawings::Manager::default();
    manager.load(&serde_json::from_str(saved).unwrap()).unwrap();
    let engine = market();
    let mut wrong = Vec::new();
    for old in manager.all() {
        let new = drawn(&old.tool);
        // A note's ink follows the chart it is drawn on, not the tool.
        let same = Drawing { style: DrawingStyle { text_color: None, ..old.style.clone() }, ..new.clone() };
        let (a, b) = (painted(&engine, &new), painted(&engine, &same));
        if a != b {
            let at = a.bytes().zip(b.bytes()).take_while(|(x, y)| x == y).count();
            let part = |t: &str| t[at.saturating_sub(120)..(at + 120).min(t.len())].to_string();
            wrong.push(format!("{}\n  new {}\n  old {}", old.tool, part(&a), part(&b)));
        }
    }
    assert!(wrong.is_empty(), "{} differ:\n{}", wrong.len(), wrong.join("\n"));
}

fn drawn(id: &str) -> Drawing {
    let tool = zentra_drawings::tool(id).unwrap();
    // Places that suit most tools: a swing, back and forth, inside the data.
    let spots: [(i64, f64); 12] = [(60, 98.0), (40, 112.0), (90, 104.0), (30, 92.0), (80, 118.0), (20, 100.0), (70, 110.0), (15, 95.0), (60, 108.0), (10, 97.0), (50, 114.0), (5, 101.0)];
    let count = match tool.points {
        0 => 6,
        n => n,
    };
    let mut anchors: Vec<Anchor> = spots.iter().take(count).map(|&(back, price)| Anchor { time_ms: T0 + (199 - back) * HOUR, price }).collect();
    match id {
        "position" => anchors = [(60, 102.0), (30, 96.0), (30, 112.0)].map(|(b, price)| Anchor { time_ms: T0 + (199 - b) * HOUR, price }).to_vec(),
        "shortposition" => anchors = [(60, 102.0), (30, 112.0), (30, 96.0)].map(|(b, price)| Anchor { time_ms: T0 + (199 - b) * HOUR, price }).to_vec(),
        "fvg" | "order-block" | "liquidity" => anchors = [(99, 105.0), (80, 106.0)].iter().take(count).map(|&(b, price)| Anchor { time_ms: T0 + (199 - b) * HOUR, price }).collect(),
        _ => {}
    }
    let mut d = Drawing::new(id, anchors);
    d.id = "dw-1".into();
    d.style = default_style(id);
    d
}

type Changes = Vec<(String, Vec<(&'static str, Value)>, Vec<(&'static str, Value)>)>;

/// The changes one row can make, as `(what, style changes)`; `before` switches on what the
/// control needs to be seen.
fn changes(d: &Drawing, row: &rows::Row) -> Changes {
    use rows::{Parts, Row};
    let s = &d.style;
    let ink = json!("#ff00ff");
    let one = |key: &'static str, v: Value| (key.to_string(), Vec::new(), vec![(key, v)]);
    let with = |before: Vec<(&'static str, Value)>, key: &'static str, v: Value| (key.to_string(), before, vec![(key, v)]);
    let list = rows::levels_of(d);
    let levels = |edit: &dyn Fn(&mut Vec<zentra_drawings::Level>)| {
        let mut l = list.clone();
        edit(&mut l);
        json!(l)
    };
    match row {
        Row::Line { parts, arrows } => {
            let mut out = Vec::new();
            if *parts != Parts::Bare {
                out.push(one("color", ink.clone()));
            }
            if *parts != Parts::Colour {
                out.push(one("lineWidth", json!(7.0)));
            }
            if matches!(parts, Parts::All | Parts::Bare) {
                let other = if s.line_style.as_deref() == Some("dotted") { "solid" } else { "dotted" };
                out.push(one("lineStyle", json!(other)));
            }
            out.extend(arrows.iter().map(|a| one(a.0, json!(!rows::flag_of(s, a.0, a.1)))));
            out
        }
        Row::Extend => vec![one("extend", json!(3))],
        Row::Check { key, default, .. } => vec![one(key, json!(!rows::flag_of(s, key, *default)))],
        Row::CheckColor { key, default, color, .. } => vec![one(key, json!(!rows::flag_of(s, key, *default))), with(vec![(key, json!(true))], color, ink)],
        Row::Color { keys, .. } => keys.iter().map(|k| one(k, ink.clone())).collect(),
        Row::Midline => {
            let on = vec![("showMidline", json!(true))];
            vec![
                one("showMidline", json!(s.show_midline != Some(true))),
                with(on.clone(), "midColor", ink),
                with(on.clone(), "midWidth", json!(7.0)),
                with(on, "midStyle", json!("solid")),
            ]
        }
        Row::Pick { key, options, default, .. } => match *key {
            "timeframe" => vec![one("choice", json!("1"))],
            "icon" => vec![one("choice", json!("diamond"))],
            "size" => vec![one("markerSize", json!(2.0))],
            _ => {
                let now = rows::value_of(s, key).unwrap_or_else(|| default.clone());
                options.iter().filter(|o| o.0 != now).map(|o| (format!("{key}={}", o.0), Vec::new(), vec![(*key, o.0.clone())])).collect()
            }
        },
        Row::Number { key, .. } => match *key {
            // Prices and ticks move the anchors, which every painter follows.
            "entry" | "target" | "stop" | "targetTicks" | "stopTicks" => Vec::new(),
            "waves" => vec![one("levels", json!(zentra_drawings::tools::sonic_circles(3)))],
            "maxCurvature" => vec![one("choice", json!("6"))],
            "vpRows" => vec![one(key, json!(7))],
            _ => vec![one(key, json!(3.0))],
        },
        Row::Toggles { items, .. } => items.iter().map(|&(key, _, default)| one(key, json!(!rows::flag_of(s, key, default)))).collect(),
        Row::Levels => {
            let first = list.iter().position(|l| l.visible != Some(false)).unwrap_or(0);
            vec![
                ("level switch".into(), vec![], vec![("levels", levels(&|l| l[first].visible = Some(false)))]),
                ("level value".into(), vec![], vec![("levels", levels(&|l| l[first].value += 0.07))]),
                ("level colour".into(), vec![], vec![("levels", levels(&|l| l.iter_mut().for_each(|l| l.color = Some("#ff00ff".into()))))]),
            ]
        }
        Row::TimeLevels => vec![one("timeLevels", json!([0.0, 0.5, 1.0]))],
        Row::Presets | Row::Heading(_) | Row::Divider => Vec::new(),
        Row::Text { styled, typed, .. } => {
            let mut out = vec![one("textColor", ink), one("fontSize", json!(31.0))];
            if *styled {
                out.extend([one("bold", json!(true)), one("italic", json!(true))]);
            }
            if *typed {
                out.push(one("text", json!("changed words")));
            }
            out
        }
        Row::Stats => zentra_drawings::tools::POSITION_STATS
            .iter()
            .map(|stat| {
                let rest: Vec<&str> = zentra_drawings::tools::POSITION_STATS.iter().map(|s| s.0).filter(|k| *k != stat.0).collect();
                (format!("stat {}", stat.0), Vec::new(), vec![("stats", json!(rest))])
            })
            .collect(),
    }
}

/// Every control of every Style and Inputs tab changes what the chart shows.
#[test]
fn every_control_changes_the_paint() {
    let engine = market();
    let mut dead = Vec::new();
    for tool in zentra_drawings::TOOLS {
        let d = drawn(tool.id);
        let inputs = if rows::tabs(tool.id).contains(&Tab::Inputs) { rows::input_rows(tool.id) } else { Vec::new() };
        for row in rows::style_rows(tool).iter().chain(&inputs) {
            let changes = changes(&d, row);
            let is_pick = matches!(row, rows::Row::Pick { .. });
            let (mut tried, mut still) = (0, Vec::new());
            for (what, before, after) in changes {
                let mut base = d.clone();
                // Labels show only with something to say.
                if base.style.text.is_none() && matches!(row, rows::Row::Text { .. }) {
                    set_style(&mut base.style, "text", &json!("abc"));
                }
                if rows::is_position(tool.id) {
                    base.style.always_show_stats = (what != "alwaysShowStats").then_some(true);
                }
                if tool.id == "trendline" && matches!(what.as_str(), "statsPosition=\"left\"" | "statsPosition=\"center\"" | "alwaysShowStats") {
                    set_style(&mut base.style, "statPrice", &json!(true));
                }
                if tool.id == "trendline" {
                    base.style.always_show_stats = Some(what != "alwaysShowStats");
                }
                if tool.id == "order-block" && what == "fade" {
                    set_style(&mut base.style, "breaker", &json!(false));
                }
                if tool.id == "fvg" && what == "stopColor" {
                    set_style(&mut base.style, "inverse", &json!(true));
                }
                if what.starts_with("labelsSize") {
                    let mut levels = rows::levels_of(&base);
                    levels.iter_mut().for_each(|l| l.label = Some("note".into()));
                    base.style.levels = Some(levels);
                }
                // A row's volume is written only where the row is tall enough.
                if what == "showValues" {
                    base.style.vp_rows = Some(5);
                }
                for (key, value) in &before {
                    set_style(&mut base.style, key, value);
                }
                let mut changed = base.clone();
                for (key, value) in &after {
                    set_tool_style(tool.id, &mut changed.style, key, value);
                }
                tried += 1;
                if painted(&engine, &base) == painted(&engine, &changed) {
                    still.push(format!("{}: {what}", tool.id));
                }
            }
            // Choices can coincide on one set of bars; a select is dead when none of them shows.
            // The date of a vertical line is drawn on the time axis, outside the drawing.
            // Here a level's name stands in for its number: the size of names changes nothing, as in today's app.
            if matches!(tool.id, "fib-circles" | "fib-arcs" | "fib-wedge" | "gann-fan" | "gann-box" | "gann-square") {
                still.retain(|w| !w.contains("labelsSize"));
            }
            if (!is_pick || still.len() == tried) && !(tool.id == "vline" && still.iter().any(|w| w.ends_with("showDate"))) {
                dead.extend(still);
            }
        }
    }
    assert!(dead.is_empty(), "{} dead:\n{}", dead.len(), dead.join("\n"));
}

/// The toolbar holds as many buttons, as wide, as the reference's (`.bar.json`: their places).
#[test]
fn every_toolbar_has_the_reference_buttons() {
    let app = crate::state::App::new_for_test();
    let mut wrong = Vec::new();
    for entry in std::fs::read_dir("../../../reference/ui/drawing-controls/tools").unwrap() {
        let path = entry.unwrap().path();
        let Some(form) = path.file_name().unwrap().to_str().unwrap().strip_suffix(".bar.json") else { continue };
        let places: Vec<(f64, f64)> = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        let d = drawn(tool_of(form));
        let t = zentra_drawings::tool(&d.tool).unwrap();
        let ours = crate::drawing_view::drawing_bar::items(&app, &d, t, t.fields, false).len();
        let theirs = places.len() - 5 - usize::from(d.tool.ends_with("position"));
        // The highlighter's width is a typed field in the reference, a picker here.
        let theirs = theirs + usize::from(d.tool == "highlighter");
        if ours != theirs {
            wrong.push(format!("{form}: {ours} buttons, reference {theirs} {:?}", places.windows(2).map(|w| (w[1].0 - w[0].0).round()).collect::<Vec<_>>()));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
