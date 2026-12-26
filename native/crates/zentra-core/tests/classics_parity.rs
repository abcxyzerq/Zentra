//! The built-in indicators against what the app they follow computed: `fixtures/classics.json`.

use std::collections::HashMap;

use serde_json::Value;
use zentra_core::indicators::ink;
use zentra_core::{IndicatorRegistry, InputValue, LineStyle, Ohlcv, PlotStyle, Rgba};

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-9 * a.abs().max(b.abs()).max(1.0)
}

fn same(got: Option<f64>, want: &Value) -> bool {
    match (got, want.as_f64()) {
        (Some(a), Some(b)) => near(a, b),
        (a, b) => a.is_none() && b.is_none(),
    }
}

fn color(v: &Value) -> Option<Rgba> {
    v.as_str().and_then(ink::parse)
}

fn bars(v: &Value) -> Vec<Ohlcv> {
    let at = |k: &str, i: usize| v[k][i].as_f64().unwrap();
    (0..v["time"].as_array().unwrap().len())
        .map(|i| Ohlcv { time_ms: v["time"][i].as_i64().unwrap(), open: at("open", i), high: at("high", i), low: at("low", i), close: at("close", i), volume: at("volume", i) })
        .collect()
}

fn check(case: &Value, sets: &HashMap<&str, Vec<Ohlcv>>) -> Result<(), String> {
    let id = case["id"].as_str().unwrap();
    // The original paints no marks for it; `core_tests.rs` checks ours.
    if id == "williams-fractal" {
        return Ok(());
    }
    let registry = IndicatorRegistry::new();
    let bars = &sets[case["bars"].as_str().unwrap()];
    let mut inputs = registry.default_inputs(id).ok_or("not in the catalog")?;
    for (k, v) in case["inputs"].as_object().unwrap() {
        let slot = inputs.get_mut(k).ok_or(format!("no input {k}"))?;
        *slot = match slot {
            InputValue::Int(_) => InputValue::Int(v.as_i64().unwrap()),
            InputValue::Float(_) => InputValue::Float(v.as_f64().unwrap()),
            InputValue::Bool(_) => InputValue::Bool(v.as_bool().unwrap()),
            InputValue::Str(_) => InputValue::Str(v.as_str().unwrap().into()),
            InputValue::Color(_) => InputValue::Color(v.as_str().unwrap().into()),
        };
    }
    let out = registry.compute(id, bars, &inputs).ok_or("computes nothing")?;
    let every = case["every"].as_u64().unwrap() as usize;
    let sampled: Vec<usize> = (0..bars.len()).filter(|i| i % every == 0 || *i >= bars.len() - 3).collect();

    let plots = case["plots"].as_array().unwrap();
    let keys: Vec<&str> = out.plots.iter().map(|p| p.id.as_str()).collect();
    let wanted: Vec<&str> = plots.iter().map(|p| p["key"].as_str().unwrap()).collect();
    if keys != wanted {
        return Err(format!("plots {keys:?}, not {wanted:?}"));
    }
    for (got, want) in out.plots.iter().zip(plots) {
        let key = &got.id;
        let kind = match got.style {
            PlotStyle::Line => "line",
            PlotStyle::StepLine => "step",
            PlotStyle::Histogram => "histogram",
            PlotStyle::Columns => "columns",
            PlotStyle::Area => "area",
            PlotStyle::Circles => "circles",
            PlotStyle::Cross => "cross",
            PlotStyle::MarkAbove | PlotStyle::MarkBelow => "mark",
        };
        let head = (kind, f64::from(got.line_width), got.pane, got.legend);
        let expect = (want["kind"].as_str().unwrap(), want["width"].as_f64().unwrap_or(1.0), want["pane"] != false, want["legend"] != false);
        if head != expect {
            return Err(format!("{key}: {head:?}, not {expect:?}"));
        }
        if got.pane && got.title != want["title"].as_str().unwrap_or_default() {
            return Err(format!("{key}: title {}, not {}", got.title, want["title"]));
        }
        for (n, &i) in sampled.iter().enumerate() {
            if !same(got.values[i], &want["values"][n]) {
                return Err(format!("{key}[{i}] = {:?}, not {}", got.values[i], want["values"][n]));
            }
            if !got.pane || got.values[i].is_none() {
                continue;
            }
            let base = ink::parse(&got.color);
            let mine = got.colors.as_ref().map_or(base, |c| c[i].or(base));
            // The original blends to no colour at all while its window is short.
            if want["colors"][n].as_str().is_some_and(|c| c.contains("NaN")) {
                continue;
            }
            let theirs = color(&want["colors"][n]).or_else(|| color(&want["color"]));
            if mine != theirs {
                return Err(format!("{key}[{i}] colour {mine:?}, not {theirs:?}"));
            }
        }
    }

    let bands = case["bands"].as_array().unwrap();
    if out.bands.len() != bands.len() {
        return Err(format!("{} fills, not {}", out.bands.len(), bands.len()));
    }
    for (got, want) in out.bands.iter().zip(bands) {
        if (got.upper_plot_id.as_str(), got.lower_plot_id.as_str()) != (want["from"].as_str().unwrap(), want["to"].as_str().unwrap()) {
            return Err(format!("fill {} runs {} to {}, not {want}", got.id, got.upper_plot_id, got.lower_plot_id));
        }
        for (n, &i) in sampled.iter().enumerate() {
            if let Some(gradient) = &got.gradient {
                let w = &want["gradient"][n];
                if w[2].as_str().is_some_and(|c| c.contains("NaN")) {
                    continue;
                }
                let ok = match gradient[i] {
                    None => w.is_null(),
                    Some(g) => near(g.top, w[0].as_f64().unwrap_or(f64::NAN)) && near(g.bottom, w[1].as_f64().unwrap_or(f64::NAN)) && Some(g.top_color) == color(&w[2]) && Some(g.bottom_color) == color(&w[3]),
                };
                if !ok {
                    return Err(format!("fill {}[{i}] = {:?}, not {w}", got.id, gradient[i]));
                }
            } else {
                let mine = got.colors.as_ref().map_or(ink::parse(&got.color), |c| c[i]);
                let theirs = if want["colors"].is_array() { color(&want["colors"][n]) } else { color(&want["color"]) };
                if mine != theirs || want["gradient"].is_array() {
                    return Err(format!("fill {}[{i}] colour {mine:?}, not {theirs:?}", got.id));
                }
            }
        }
    }

    let levels: Vec<_> = out
        .hlines
        .iter()
        .map(|l| {
            let style = match l.style {
                LineStyle::Solid => "solid",
                LineStyle::Dashed => "dashed",
                LineStyle::Dotted => "dotted",
            };
            (l.price, ink::parse(&l.color), style)
        })
        .collect();
    let expect: Vec<_> = case["levels"].as_array().unwrap().iter().map(|l| (l["price"].as_f64().unwrap(), color(&l["color"]), l["style"].as_str().unwrap_or("solid"))).collect();
    if levels != expect {
        return Err(format!("levels {levels:?}, not {expect:?}"));
    }

    let lines = case["lines"].as_array().unwrap();
    if out.lines.len() != lines.len() {
        return Err(format!("{} lines, not {}", out.lines.len(), lines.len()));
    }
    for (got, want) in out.lines.iter().zip(lines) {
        let time = |x: f64| bars[x as usize].time_ms as f64;
        let mine = [time(got.x1), got.y1, time(got.x2), got.y2];
        if !mine.iter().enumerate().all(|(i, v)| near(*v, want["points"][i].as_f64().unwrap())) || ink::parse(&got.color) != color(&want["color"]) || f64::from(got.width) != want["width"].as_f64().unwrap() {
            return Err(format!("{}: {mine:?} {}, not {want}", got.id, got.color));
        }
    }
    Ok(())
}

#[test]
fn every_built_in_indicator_matches_its_reference() {
    let fixture: Value = serde_json::from_str(include_str!("fixtures/classics.json")).unwrap();
    let sets: HashMap<&str, Vec<Ohlcv>> = fixture["bars"].as_object().unwrap().iter().map(|(k, v)| (k.as_str(), bars(v))).collect();
    let cases = fixture["cases"].as_array().unwrap();
    let covered: std::collections::HashSet<&str> = cases.iter().map(|c| c["id"].as_str().unwrap()).collect();
    let failed: Vec<String> = cases.iter().filter_map(|c| check(c, &sets).err().map(|e| format!("{} on {} {}: {e}", c["id"], c["bars"], c["inputs"]))).collect();
    let missing: Vec<&str> = IndicatorRegistry::new().list().iter().map(|d| d.id).filter(|id| !covered.contains(id)).collect();
    assert!(missing.is_empty(), "no case for {missing:?}");
    assert!(failed.is_empty(), "{} of {} cases differ:\n{}", failed.len(), cases.len(), failed.join("\n"));
}
