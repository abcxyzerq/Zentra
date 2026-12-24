//! The old Zentra data, read and turned into the native app's documents.
//!
//! The old folder is only read. The result is written to a staging folder inside the native data
//! folder and moved into place by [`apply_pending`] before anything else opens the data, so an
//! import that fails leaves the native data as it was. What has no native place is counted in the
//! [`Report`], and every old text is kept in `old-data-kept.json`.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use zentra_backend::storage::atomic_write;
use zentra_drawings::{DrawingStyle, Level, Magnet, Settings, default_style, tool};
use zentra_workspace::app::App as Doc;
use zentra_workspace::shortcuts::COMMANDS;

use super::drawing_store::file_key;
use super::persist::{LAYOUTS_KEY, WORKSPACE_KEY};
use super::study_app;

/// The first tab's key in today's app; the others and the layouts are named after it.
const MAIN: &str = "vela-desktop-mt5";
const DRAWINGS: &str = "vela-desktop-drawings-";
const STAGING: &str = "import-staging";
const READY: &str = "import-ready";
pub const REPORT_FILE: &str = "import-report.json";
pub const KEPT_FILE: &str = "old-data-kept.json";

/// Saved under the same key and in the same form by both apps.
const SAME: [&str; 13] = [
    "vela-desktop-trade-display",
    "vela-desktop-trade-sizing",
    "vela-desktop-initial-stops",
    "vela-desktop-price-alerts",
    "zentra-trade-guards",
    "zentra-trade-guard-day",
    "zentra-news-calendar",
    "zentra.scripts",
    "zentra.scripts.drafts",
    "zentra.strategies",
    "zentra.strategies.orders",
    "zentra.backtest",
    "zentra.backtest.presets",
];

/// Keys today's app keeps only in the web view's own storage, which cannot be read from here.
pub const WEB_ONLY: [&str; 17] = [
    "zentra.settings",
    "vela-desktop-shortcuts",
    "vela-desktop-favorites-mode",
    "vela-desktop-trade-display",
    "vela-desktop-trade-sizing",
    "vela-desktop-initial-stops",
    "vela-desktop-price-alerts",
    "zentra-trade-guards",
    "zentra-trade-guard-day",
    "zentra-news-calendar",
    "zentra.scripts",
    "zentra.scripts.drafts",
    "zentra.strategies",
    "zentra.strategies.orders",
    "zentra.algo.live",
    "zentra.backtest",
    "zentra.backtest.presets",
];

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Report {
    /// `(kind, name, count)` of what has no native place.
    pub lost: Vec<(String, String, u32)>,
    /// Files whose text could not be understood.
    pub broken: Vec<String>,
    /// Web view storage keys that were not among the files.
    pub web: Vec<String>,
    pub charts: u32,
    pub drawings: u32,
    pub journal: bool,
}

#[derive(Default)]
struct Losses(BTreeMap<(String, String), u32>);

impl Losses {
    fn add(&mut self, kind: &str, name: impl Into<String>) {
        *self.0.entry((kind.into(), name.into())).or_default() += 1;
    }
}

#[derive(Debug, Default)]
pub struct Converted {
    /// Native preset key to text.
    pub files: BTreeMap<String, String>,
    pub report: Report,
}

fn text(v: &Value) -> Option<&str> {
    v.as_str().filter(|s| !s.is_empty())
}

fn object(v: &Value) -> Map<String, Value> {
    v.as_object().cloned().unwrap_or_default()
}

fn parse(files: &BTreeMap<String, String>, key: &str, broken: &mut BTreeSet<String>) -> Option<Value> {
    let raw = files.get(key)?;
    let v = serde_json::from_str(raw).ok();
    if v.is_none() {
        broken.insert(key.to_string());
    }
    v
}

// ---- drawings ----

/// The native tool of an old drawing type.
pub fn native_tool(old: &str) -> Option<&'static str> {
    let id = match old {
        "fibextension" => "fib-ext",
        "fibextensiontrend" => "fib-extension",
        "fibfan" => "fib-ratio-fan",
        "fibspeedfan" => "fib-fan",
        "trendfibtime" => "fib-trend-time",
        "fairvaluegap" => "fvg",
        "flattopbottom" => "flat-channel",
        "regressionchannel" => "regression-trend",
        "arrow" => "arrow-line",
        "arrowmarkup" => "arrow-up",
        "arrowmarkdown" => "arrow-down",
        "box" => "rect",
        "anchoredvolumeprofile" => "anchored-vp",
        "iconstamp" => "icon",
        "freehand" => "brush",
        _ => {
            let bare = |s: &str| s.replace('-', "");
            return zentra_drawings::TOOLS.iter().find(|t| bare(t.id) == bare(old)).map(|t| t.id);
        }
    };
    tool(id).map(|t| t.id)
}

/// `#rrggbbaa` as the colour and its opacity.
fn split(colour: &str) -> (String, Option<f64>) {
    match colour.strip_prefix('#').filter(|h| h.len() == 8 && h.is_ascii()) {
        Some(h) => (format!("#{}", &h[..6]), u8::from_str_radix(&h[6..], 16).ok().map(|a| f64::from(a) / 255.0)),
        None => (colour.to_string(), None),
    }
}

/// Values of old drawing options that are the old app's own defaults: nothing of the user's.
fn is_default(key: &str, v: &Value) -> bool {
    if matches!(v, Value::Null | Value::Bool(false)) || matches!(v.as_str(), Some("" | "auto" | "default" | "normal")) {
        return true;
    }
    match key {
        "tick" | "stats" | "qtyPrecision" | "statsPosition" | "showTimeLabel" | "showPrice" | "showDate" | "extend" | "fade" => true,
        "fills" => v == 2,
        "lotSize" | "multiplier" => v == 1,
        "numbersSize" => v == "small",
        "waveCount" => v == 6,
        "valueAreaPct" => v == 70,
        "widthPct" => v == 30,
        "anchor" => v == "left" || v == "right",
        "volumeMode" => v == "updown",
        "priceLabels" | "showProfile" | "showVah" | "showVal" | "showPoc" | "breaker" | "markSweep" | "border" | "showR2"
        | "showLeftLabels" | "showRightLabels" | "showTopLabels" | "showBottomLabels" => v == true,
        "midStyle" | "upperStyle" | "lowerStyle" | "vahStyle" | "valStyle" | "pocStyle" => v == "solid",
        "developingPocStyle" | "developingVaStyle" => v == "dotted",
        "developingPocColor" | "developingVaColor" => v == "#2962ff",
        "vahColor" | "valColor" => v == "#787b86",
        "vaUpColor" => v == "#089981BF",
        "vaDownColor" => v == "#f23645BF",
        _ => false,
    }
}

/// A setting the native drawing keeps under its own name, or under `carry`'s for it.
fn put(st: &mut DrawingStyle, key: &str, value: Value) {
    let Ok(Value::Object(mut fields)) = serde_json::to_value(&*st) else { return };
    fields.insert(key.to_string(), value);
    if let Ok(next) = serde_json::from_value(Value::Object(fields)) {
        *st = next;
    }
}

/// Copies an old property that a native painter reads. False when it is not one of those.
fn carry(st: &mut DrawingStyle, id: &str, key: &str, v: &Value) -> bool {
    let fib = id.starts_with("fib-") || id.starts_with("gann-");
    let profile = matches!(id, "anchored-vp" | "fixed-range-vp");
    let position = matches!(id, "position" | "shortposition");
    let zone = matches!(id, "fvg" | "order-block" | "liquidity");
    let lines = matches!(id, "anchored-vwap" | "regression-trend");
    let name = match key {
        "background" | "showPrices" | "labelSide" | "labelsSize" | "numbersSize" | "logScale" | "reverse" | "trendLine" if fib => key,
        "showRatios" if fib => key,
        "showRatios" if id.ends_with("sonic") => "ratios",
        "showLeftLabels" if id == "gann-box" => "leftLabels",
        "showRightLabels" if id == "gann-box" => "rightLabels",
        "showTopLabels" if id == "gann-box" => "topLabels",
        "showBottomLabels" if id == "gann-box" => "bottomLabels",
        "showAngles" if id == "gann-box" => "angles",
        "widthPct" | "vaUpColor" | "vaDownColor" | "showVah" | "showVal" | "showPoc" | "showValues" | "showProfile"
        | "showDevelopingPoc" | "showDevelopingVa" | "pocColor" | "vahColor" | "valColor" | "developingPocColor"
        | "developingVaColor" | "vahStyle" | "valStyle" | "pocStyle" | "developingPocStyle" | "developingVaStyle" | "volumeMode" | "valueAreaPct" | "priceLabels"
            if profile => key,
        "anchor" if profile => "placement",
        "upperColor" | "lowerColor" | "upperStyle" | "lowerStyle" if lines => key,
        "upperFill" | "lowerFill" | "showR2" if id == "regression-trend" => key,
        "midColor" | "midStyle" if matches!(id, "regression-trend" | "rect") => key,
        "midWidth" if id == "rect" => key,
        "midline" if id == "rect" => "showMidline",
        "bandFill" | "multiplier" if id == "anchored-vwap" => key,
        "midColor" if id == "anchored-vwap" => "color",
        "midStyle" if id == "anchored-vwap" => "lineStyle",
        "extend" if zone => "until",
        "range" if id == "order-block" => "zone",
        "border" | "fade" | "inverse" | "breaker" | "midline" | "markSweep" if zone => key,
        "lotSize" | "qtyPrecision" | "compact" | "priceLabels" | "alwaysShowStats" | "riskUnit" if position => key,
        "showPrice" | "showDate" if id == "date-price-range" => key,
        "stats" if position => {
            let shown: Vec<&String> = v.as_object().into_iter().flatten().filter(|(_, on)| **on == true).map(|(k, _)| k).collect();
            put(st, key, json!(shown));
            return true;
        }
        "waveCount" if matches!(id, "sonic" | "supersonic") => {
            if let Some(n) = v.as_u64().filter(|n| *n != 6) {
                st.levels = Some(zentra_drawings::tools::sonic_circles(n.min(24) as u32));
            }
            return true;
        }
        "showOn" => key,
        _ => return false,
    };
    put(st, name, v.clone());
    true
}

/// Style, props and text of an old drawing (or tool default) as the native style of `id`.
fn style_of(id: &str, old: &Value, losses: &mut Losses) -> DrawingStyle {
    let mut st = default_style(id);
    let s = &old["style"];
    let string = |v: &Value| v.as_str().map(str::to_string);
    if let Some(c) = string(&s["lineColor"]) {
        st.color = Some(c);
    }
    if let Some(w) = s["lineWidth"].as_f64() {
        st.line_width = Some(w);
    }
    if let Some(d) = string(&s["lineStyle"]) {
        st.line_style = Some(d);
    }
    // A saved style is whole: without a fill it has none, whatever a new drawing starts with.
    if s.is_object() {
        st.fill_color = None;
        st.fill_opacity = None;
    }
    if let Some(c) = text(&s["fillColor"]) {
        // These two boxes take the alpha with the colour.
        if matches!(id, "callout" | "comment") {
            st.fill_color = Some(c.to_string());
        } else {
            let (colour, alpha) = split(c);
            st.fill_color = Some(colour);
            st.fill_opacity = alpha.or(st.fill_opacity);
        }
    }
    for (key, v) in object(s) {
        match key.as_str() {
            "lineColor" | "lineWidth" | "lineStyle" | "fillColor" => {}
            "arrowRight" => st.arrow_right = v.as_bool(),
            "arrowLeft" => st.arrow_left = v.as_bool(),
            "extendLeft" => st.extend_left = v.as_bool(),
            "extendRight" => st.extend_right = v.as_bool(),
            _ => losses.add("drawing_option", format!("{id}: {key}")),
        }
    }
    let t = &old["text"];
    if let Some(v) = string(&t["value"]) {
        st.text = Some(v);
    }
    if let Some(c) = string(&t["color"]) {
        st.text_color = Some(c);
    }
    match t["size"].as_str() {
        Some("tiny") => st.font_size = Some(10.0),
        Some("small") => st.font_size = Some(12.0),
        Some("normal") => st.font_size = Some(14.0),
        Some("large") => st.font_size = Some(18.0),
        Some("huge") => st.font_size = Some(28.0),
        _ => st.font_size = t["size"].as_f64().map(|n| n.clamp(6.0, 48.0)).or(st.font_size),
    }
    for key in ["hAlign", "vAlign"] {
        if let Some(v) = text(&t[key]) {
            put(&mut st, key, json!(v));
        }
    }
    st.bold = t["bold"].as_bool().or(st.bold);
    st.italic = t["italic"].as_bool().or(st.italic);

    let p = object(&old["props"]);
    for (key, v) in &p {
        if carry(&mut st, id, key, v) {
            continue;
        }
        let used = match (key.as_str(), id) {
            ("levels", _) => {
                let list = v.as_array().into_iter().flatten().filter_map(|l| {
                    Some(Level { value: l["ratio"].as_f64()?, color: string(&l["color"]), visible: l["enabled"].as_bool(), label: string(&l["label"]) })
                });
                st.levels = Some(list.collect());
                if id == "gann-box" && v[0].get("timeEnabled").is_some() {
                    let times: Vec<f64> = v.as_array().into_iter().flatten().filter(|l| l["timeEnabled"] == true).filter_map(|l| l["ratio"].as_f64()).collect();
                    put(&mut st, "timeLevels", json!(times));
                }
                tool(id).is_some_and(|t| t.fields & zentra_drawings::LEVELS != 0)
            }
            ("profitColor" | "upColor", _) | ("lossColor" | "downColor", _) => match text(v) {
                Some(c) => {
                    // Each side keeps its own opacity in its colour.
                    let whole = if c.len() == 7 { format!("{c}ff") } else { c.to_string() };
                    if matches!(key.as_str(), "profitColor" | "upColor") {
                        st.profit_color = Some(whole);
                    } else {
                        st.stop_color = Some(whole);
                    }
                    true
                }
                None => true,
            },
            ("accountSize", _) => {
                st.account_size = v.as_f64();
                true
            }
            ("risk", _) => {
                st.risk_percent = v.as_f64();
                true
            }
            ("rows", _) => {
                st.vp_rows = v.as_u64().and_then(|n| u32::try_from(n).ok());
                true
            }
            ("maxCurvature", "dedekind") => {
                st.choice = v.as_u64().map(|n| n.to_string());
                true
            }
            ("mach", _) => {
                st.mach = v.as_f64();
                true
            }
            ("timeframe", "magnifier") => {
                st.choice = text(v).filter(|t| *t != "auto").map(str::to_string);
                true
            }
            ("glyph", _) => {
                let shape = v.as_str().and_then(|v| zentra_drawings::tools::GLYPHS.iter().find(|g| g.1 == v.trim_end_matches('\u{fe0e}')));
                st.choice = shape.map(|g| g.0.to_string());
                shape.is_some()
            }
            ("size", _) => {
                st.marker_size = match v.as_str() {
                    Some("small") => Some(16.0 / 22.0),
                    Some("large") => Some(32.0 / 22.0),
                    Some("huge") => Some(2.0),
                    _ => None,
                };
                true
            }
            (
                "middlePoint" | "priceLabels" | "statPrice" | "statPercent" | "statBars" | "statTime" | "statAngle" | "alwaysShowStats",
                "trendline",
            ) => {
                let on = v.as_bool();
                let slot = match key.as_str() {
                    "middlePoint" => &mut st.middle_point,
                    "priceLabels" => &mut st.price_labels,
                    "statPrice" => &mut st.stat_price,
                    "statPercent" => &mut st.stat_percent,
                    "statBars" => &mut st.stat_bars,
                    "statTime" => &mut st.stat_time,
                    "statAngle" => &mut st.stat_angle,
                    _ => &mut st.always_show_stats,
                };
                *slot = on;
                on.is_some()
            }
            ("statsPosition", "trendline") => {
                st.stats_position = string(v);
                true
            }
            ("showTimeLabel", "vline") => {
                st.show_date = v.as_bool();
                true
            }
            ("showPriceLabel", "hline") => {
                st.show_prices = v.as_bool();
                true
            }
            _ => false,
        };
        if !used && !is_default(key, v) {
            losses.add("drawing_option", format!("{id}: {key}"));
        }
    }
    st
}

/// One old drawing as a native one; what is not understood stays as it was.
fn drawing(old: &Value, losses: &mut Losses) -> Value {
    let kind = old["type"].as_str().unwrap_or_default();
    let Some(id) = native_tool(kind) else {
        losses.add("drawing", kind);
        return old.clone();
    };
    let mut st = style_of(id, old, losses);
    if let Some(shown) = old.get("showOn").filter(|v| v.is_array()) {
        put(&mut st, "showOn", shown.clone());
    }
    let anchors: Vec<Value> = old["anchors"].as_array().into_iter().flatten().map(|a| json!({ "time": a["time"], "price": a["price"] })).collect();
    // One saved before these two could be turned off reads the other way round, without the line.
    if id == "fib-retracement" {
        let had = |key: &str| old["props"].get(key).is_some();
        for (key, value) in [("reverse", true), ("trendLine", false)] {
            if !had(key) {
                put(&mut st, key, json!(value));
            }
        }
    }
    if id == "fvg" && anchors.len() == 1 {
        st.choice = Some(zentra_drawings::DETECT.into());
    }
    let pane = match old["paneId"].as_str() {
        None | Some("price") => "main",
        Some(other) => {
            losses.add("drawing_pane", other);
            other
        }
    };
    json!({
        "id": old["id"],
        "type": id,
        "paneId": pane,
        "anchors": anchors,
        "style": st,
        "locked": old["locked"].as_bool().unwrap_or(false),
        "visible": old["visible"].as_bool().unwrap_or(true),
        "zOrder": old["zIndex"].as_f64().unwrap_or(0.0),
        // The candles are at 0.
        "over": old["zIndex"].as_f64().unwrap_or(0.0) > 0.0,
    })
}

/// A symbol from the name of its drawing file.
fn symbol_of(key: &str) -> Option<String> {
    let mut bytes = Vec::new();
    let mut rest = key.strip_prefix(DRAWINGS)?.bytes();
    while let Some(b) = rest.next() {
        if b == b'_' {
            let hex = [rest.next()?, rest.next()?];
            bytes.push(u8::from_str_radix(std::str::from_utf8(&hex).ok()?, 16).ok()?);
        } else {
            bytes.push(b);
        }
    }
    String::from_utf8(bytes).ok()
}

// ---- charts ----

/// Today's chart settings that have a native name.
const CONFIG: [(&str, &str); 34] = [
    ("priceScale.invert", "invertScale"),
    ("priceScale.labelsVisible", "axisLabels"),
    ("priceScale.priceLabel", "lastPriceLabel"),
    ("priceScale.countdown", "countdown"),
    ("priceScale.bidAskLines", "bidAskLines"),
    ("layout.background", "background"),
    ("layout.textColor", "textColor"),
    ("layout.fontSize", "textSize"),
    ("layout.indicatorTextSize", "indicatorTextSize"),
    ("panes.separatorColor", "separatorColor"),
    ("grid.vertLines.visible", "gridVertical"),
    ("grid.horzLines.visible", "gridHorizontal"),
    ("grid.vertLines.color", "gridColor"),
    ("margins.top", "marginTop"),
    ("margins.bottom", "marginBottom"),
    ("margins.right", "rightOffset"),
    ("priceScale.borderColor", "scaleBorderColor"),
    ("priceScale.currentPriceLine", "showLastPriceLine"),
    ("priceScale.animateLastPrice", "animatePrice"),
    ("crosshair.color", "crosshairColor"),
    ("crosshair.width", "crosshairWidth"),
    ("crosshair.style", "crosshairStyle"),
    ("animations.zoom", "animateZoom"),
    ("animations.pan", "panMomentum"),
    ("animations.autoscale", "animatePriceScale"),
    ("animations.intro", "revealOnLoad"),
    ("series.spacing", "candleSpacing"),
    ("sessionBreaks", "sessionBreaks"),
    ("showLastPriceLine", "showLastPriceLine"),
    ("includeOverlaysInAutoScale", "includeOverlaysInAutoScale"),
    ("candles.upColor", "candles.up"),
    ("candles.downColor", "candles.down"),
    ("candles.bodyVisible", "candles.body"),
    ("candles.wickVisible", "candles.wick"),
];
const CONFIG_EDGES: [(&str, &str); 5] = [
    ("candles.borderVisible", "candles.borders"),
    ("candles.borderUpColor", "candles.borderUp"),
    ("candles.borderDownColor", "candles.borderDown"),
    ("candles.wickUpColor", "candles.wickUp"),
    ("candles.wickDownColor", "candles.wickDown"),
];

/// Today's defaults of the settings without a native name: only a change is reported.
fn config_default(path: &str) -> Option<Value> {
    Some(match path {
        "crosshair.opacity" => json!(0.4),
        "crosshair.labelBackground" => json!("#595959"),
        "priceScale.log" | "priceScale.priceOnly" => json!(false),
        "marks.visible" => json!(true),
        "trades.visible" | "trades.labels" | "trades.qty" => json!(true),
        "trades.longColor" => json!("#2962ff"),
        "trades.shortColor" => json!("#f23645"),
        "trades.exitColor" => json!("#d500f9"),
        "bars.upColor" => json!("#6fa893"),
        "bars.downColor" => json!("#bd625c"),
        "line.color" | "area.lineColor" => json!("#3b82f6"),
        "line.width" | "area.width" | "baseline.width" => json!(2),
        "area.topColor" => json!("rgba(59,130,246,0.28)"),
        "area.bottomColor" => json!("rgba(59,130,246,0.02)"),
        "baseline.topLineColor" => json!("#089981"),
        "baseline.bottomLineColor" => json!("#f23645"),
        "baseline.topFillColor" => json!("rgba(8,153,129,0.25)"),
        "baseline.topFillColor2" => json!("rgba(8,153,129,0.05)"),
        "baseline.bottomFillColor" => json!("rgba(242,54,69,0.25)"),
        "baseline.bottomFillColor2" => json!("rgba(242,54,69,0.05)"),
        "baseline.baselineLevel" => json!(50),
        "sessions.premarketColor" => json!("rgba(255,152,0,0.08)"),
        "sessions.postmarketColor" | "sessions.extendedColor" => json!("rgba(41,98,255,0.08)"),
        _ => return None,
    })
}

fn leaves(prefix: &str, v: &Value, out: &mut Vec<(String, Value)>) {
    match v.as_object() {
        Some(m) => {
            for (k, v) in m {
                let path = if prefix.is_empty() { k.clone() } else { format!("{prefix}.{k}") };
                leaves(&path, v, out);
            }
        }
        None => out.push((prefix.to_string(), v.clone())),
    }
}

/// Today's saved renderer settings as the native chart's.
fn config(old: &Value, losses: &mut Losses) -> Value {
    let mut out = Map::new();
    let mut candles = Map::new();
    let mut all = Vec::new();
    leaves("", old, &mut all);
    for (path, v) in &all {
        // Version, drawing order and the time zone the chart already has.
        if path == "version" || path.starts_with("stacking.") || path == "timeScale.timezone" || path == "series.style" || v.is_null() {
            continue;
        }
        if let Some((_, to)) = CONFIG.iter().chain(&CONFIG_EDGES).find(|c| c.0 == path) {
            match to.strip_prefix("candles.") {
                Some(part) => candles.insert(part.into(), v.clone()),
                None => out.insert((*to).into(), v.clone()),
            };
            continue;
        }
        let same = match path.as_str() {
            "grid.horzLines.color" => Some(v) == all.iter().find(|a| a.0 == "grid.vertLines.color").map(|a| &a.1),
            "layout.fontFamily" => v.as_str().is_some_and(|f| f.contains("Inter")),
            "priceScale.mode" => matches!(v.as_str(), Some("price" | "percentage" | "indexed")),
            // Kept by themes before the present ones, never chosen by hand.
            "bars.upColor" if v == "#089981" || v == "#6fbfa8" => true,
            "bars.downColor" if v == "#f23645" || v == "#e0879d" => true,
            p => config_default(p).is_some_and(|d| d.as_f64().map_or(d == *v, |d| v.as_f64() == Some(d))),
        };
        if !same {
            losses.add("setting", path);
        }
    }
    let at = |path: &str| all.iter().find(|a| a.0 == path).map(|a| &a.1);
    let mode = match at("priceScale.mode").and_then(Value::as_str) {
        _ if at("priceScale.log") == Some(&Value::Bool(true)) => Some("logarithmic"),
        Some(m @ ("percentage" | "indexed")) => Some(m),
        _ => None,
    };
    if let Some(mode) = mode {
        out.insert("priceScale".into(), json!(mode));
        // The logarithmic switch has its native place.
        losses.0.remove(&("setting".into(), "priceScale.log".into()));
    }
    if at("priceScale.priceOnly") == Some(&Value::Bool(true)) {
        out.insert("includeOverlaysInAutoScale".into(), json!(false));
        losses.0.remove(&("setting".into(), "priceScale.priceOnly".into()));
    }
    if !candles.is_empty() {
        out.insert("candles".into(), Value::Object(candles));
    }
    Value::Object(out)
}

/// A saved indicator list, `{manifest, natives}`, whether it showed volume, and that one's layer.
/// `layers` has the others' by the number each got when it was loaded.
fn indicators(old: &Value, layers: &Value, losses: &mut Losses) -> (Value, bool, Option<f64>) {
    let mut list = Vec::new();
    let mut volume = false;
    let mut volume_z = None;
    let mut count = 0;
    let core = zentra_core::IndicatorRegistry;
    for entry in old["manifest"].as_array().into_iter().flatten() {
        let name = entry.as_str().or_else(|| entry["name"].as_str()).unwrap_or("?");
        losses.add("script_indicator", name);
    }
    for entry in old["natives"].as_array().into_iter().flatten() {
        let Some(id) = entry.as_str().or_else(|| entry["type"].as_str()) else {
            losses.add("indicator", "?");
            continue;
        };
        let visible = entry["hidden"] != true;
        count += 1;
        let z = layers[format!("native-{count}")].as_f64();
        if id == "volume" {
            volume |= visible;
            volume_z = z;
            continue;
        }
        let defaults = core
            .default_inputs(id)
            .map(|m| m.into_iter().collect::<BTreeMap<_, _>>())
            .or_else(|| study_app::descriptor(id).map(|d| zentra_indicators::default_inputs(&(d.inputs)()).into_iter().collect()));
        let Some(defaults) = defaults else {
            losses.add("indicator", id);
            continue;
        };
        let mut inputs = Map::new();
        for (key, v) in object(&entry["inputs"]) {
            if defaults.get(&key).is_some_and(|d| super::cell::value_to_input(&v, d).is_some()) {
                inputs.insert(key, v);
            } else {
                losses.add("indicator_input", format!("{id}: {key}"));
            }
        }
        for key in object(entry).keys().filter(|k| !matches!(k.as_str(), "type" | "inputs" | "hidden")) {
            losses.add("indicator_input", format!("{id}: {key}"));
        }
        let mut out = json!({ "id": id, "visible": visible, "inputs": inputs });
        if let Some(z) = z {
            out["z"] = json!(z);
        }
        list.push(out);
    }
    (Value::Array(list), volume, volume_z)
}

/// What the tabs share, gathered from their saved states.
#[derive(Default)]
struct Shared {
    favorites: Vec<String>,
    symbols: Vec<String>,
    timeframes: Vec<String>,
    indicators: Vec<String>,
    templates: Map<String, Value>,
    settings: Settings,
    charts: u32,
}

/// Markets carried the name of their source; here they have one.
fn bare_symbols(v: &mut Value) {
    match v {
        Value::String(s) => {
            if let Some(bare) = s.strip_prefix("mt5:") {
                *s = bare.to_string();
            }
        }
        Value::Array(list) => list.iter_mut().for_each(bare_symbols),
        Value::Object(fields) => fields.values_mut().for_each(bare_symbols),
        _ => {}
    }
}

/// A tab's (or a layout preset's) saved state, converted in place. Its drawings are taken out.
fn state(old: &mut Value, shared: &mut Shared, losses: &mut Losses, settings: Option<&Value>) -> Vec<(String, Value)> {
    let mut drawings = Vec::new();
    bare_symbols(old);
    let Some(m) = old.as_object_mut() else { return drawings };
    if let Some(s) = settings {
        for key in ["theme", "timezone"] {
            if let Some(v) = s.get(key) {
                m.insert(key.into(), v.clone());
            }
        }
    }
    for id in m.remove("favorites").iter().flat_map(|v| v.as_array()).flatten().filter_map(Value::as_str) {
        match native_tool(id) {
            Some(t) if !shared.favorites.iter().any(|f| f == t) => shared.favorites.push(t.to_string()),
            Some(_) => {}
            None => losses.add("favorite_tool", id),
        }
    }
    for s in m.remove("symbolFavorites").iter().flat_map(|v| v.as_array()).flatten().filter_map(Value::as_str) {
        if !shared.symbols.iter().any(|f| f == s) {
            shared.symbols.push(s.to_string());
        }
    }
    for t in m.remove("timeframeFavorites").iter().flat_map(|v| v.as_array()).flatten().filter_map(Value::as_str) {
        let t = zentra_core::normalize_timeframe(t);
        if !shared.timeframes.contains(&t) {
            shared.timeframes.push(t);
        }
    }
    for v in m.remove("indicatorFavorites").iter().flat_map(|v| v.as_array()).flatten() {
        let name = v.as_str().unwrap_or("?");
        let core = zentra_core::IndicatorRegistry;
        if core.default_inputs(name).is_none() && study_app::descriptor(name).is_none() {
            losses.add("indicatorFavorites", name);
        } else if !shared.indicators.iter().any(|i| i == name) {
            shared.indicators.push(name.to_string());
        }
    }
    for t in m.remove("indicatorTemplates").iter().flat_map(|v| v.as_array()).flatten() {
        if let Some(name) = text(&t["name"])
            && !shared.templates.contains_key(name)
        {
            let (list, volume, z) = indicators(&t["indicators"], &Value::Null, losses);
            let mut template = json!({ "indicators": list, "volumeOff": !volume });
            if let Some(z) = z {
                template["volumeZ"] = json!(z);
            }
            shared.templates.insert(name.into(), template);
        }
    }
    if let Some(tools) = m.remove("drawingTools") {
        for (old_id, default) in object(&tools["defaults"]) {
            match native_tool(&old_id) {
                Some(id) => {
                    let style = style_of(id, &default, losses);
                    shared.settings.templates.insert(id.into(), DrawingStyle { text: None, ..style });
                }
                None => losses.add("drawing", old_id),
            }
        }
        match tools["magnet"].as_str() {
            Some("weak") => shared.settings.magnet = Magnet::Weak,
            Some("strong") => shared.settings.magnet = Magnet::Strong,
            _ => {}
        }
        shared.settings.keep_drawing |= tools["stay"] == true;
    }
    for chart in m.get_mut("charts").and_then(Value::as_array_mut).into_iter().flatten() {
        let Some(c) = chart.as_object_mut() else { continue };
        shared.charts += 1;
        if let Some(s) = settings {
            if let Some(v) = s.get("priceStyle") {
                c.insert("priceStyle".into(), v.clone());
            }
            if let Some(v) = s.get("config") {
                c.insert("rendererConfig".into(), v.clone());
            }
            for (k, v) in object(&s["prefs"]) {
                c.insert(if k == "parts" { "statuslineParts".into() } else { k }, v);
            }
        }
        if let Some(kind) = c.get("priceStyle").and_then(Value::as_str) {
            let kind = match kind {
                "hollow" => "hollow-candle",
                "heikinashi" => "heikin-ashi",
                "step" | "stepline" => "step-line",
                other => other,
            };
            match zentra_core::ChartType::from_id(kind) {
                Some(k) => c.insert("priceStyle".into(), json!(k.id())),
                None => {
                    losses.add("chart_type", kind);
                    c.remove("priceStyle")
                }
            };
        }
        for (part, on) in c.get("statuslineParts").map(object).unwrap_or_default() {
            // The chart bar names the market: the symbol's name and picture show nowhere else.
            if on == false && !matches!(part.as_str(), "market" | "ohlc" | "change" | "logo" | "name") {
                losses.add("setting", format!("statusline.{part}"));
            }
        }
        let layers = c.get("rendererConfig").map_or(Value::Null, |cfg| cfg["stacking"]["series"].clone());
        if let Some(cfg) = c.get("rendererConfig") {
            let converted = config(cfg, losses);
            c.insert("rendererConfig".into(), converted);
        }
        // A chart that never saved a list showed volume alone.
        let (list, volume, z) = c.get("indicators").map_or((json!([]), true, None), |i| indicators(i, &layers, losses));
        c.insert("volumeOff".into(), json!(!volume));
        if let Some(z) = z {
            c.insert("volumeZ".into(), json!(z));
        }
        c.insert("indicators".into(), list);
        if let (Some(d), Some(symbol)) = (c.remove("drawings"), c.get("symbol").and_then(Value::as_str)) {
            drawings.extend(zentra_workspace::drawings::list(Some(&d)).into_iter().map(|d| (symbol.to_string(), d)));
        }
    }
    drawings
}

/// Every old text, by key, as the native app's files.
pub fn convert(files: &BTreeMap<String, String>) -> Converted {
    let mut out = Converted::default();
    let mut losses = Losses::default();
    let mut broken = BTreeSet::new();
    let mut shared = Shared::default();
    let settings = parse(files, "zentra.settings", &mut broken);
    let layouts_key = format!("{MAIN}-layouts");
    let tabs_key = format!("{MAIN}-tabs");

    // Tabs.
    let (_, ids, kinds) = zentra_workspace::app::read_tab_list(files.get(&tabs_key).map(String::as_str), &["journal", "backtest", "script", "strategies", "trade"]);
    let mut states = BTreeMap::new();
    let mut chart_drawings = Vec::new();
    for id in &ids {
        let key = if id == "main" { MAIN.to_string() } else { format!("{MAIN}-tab-{id}") };
        if let Some(tool) = kinds.get(id) {
            losses.add("tool_tab", tool.as_str());
        }
        let Some(raw) = files.get(&key) else { continue };
        let raw = zentra_indicators::add_session_indicators(raw).unwrap_or_else(|| raw.clone());
        match serde_json::from_str::<Value>(&raw) {
            Ok(mut v) => {
                chart_drawings.extend(state(&mut v, &mut shared, &mut losses, settings.as_ref()));
                states.insert(key, v.to_string());
            }
            Err(_) => {
                broken.insert(key);
            }
        }
    }
    if let Some(raw) = files.get(&tabs_key) {
        parse(files, &tabs_key, &mut broken);
        states.insert(tabs_key.clone(), raw.clone());
    }
    let has_tabs = !states.is_empty();
    let mut doc = Doc::from_legacy(MAIN, &states, &["desktop.backtest", "desktop.journal", "desktop.script", "desktop.strategies"]).app;
    for tab in doc.windows.iter_mut().flat_map(|w| w.tabs.iter_mut()) {
        tab.tool = tab.tool.take().and_then(|t| Some(t.strip_prefix("desktop.")?.to_string()));
    }
    let out_charts = shared.charts;

    // Saved layouts.
    if let Some(raw) = files.get(&layouts_key) {
        let raw = zentra_indicators::add_session_indicators(raw).unwrap_or_else(|| raw.clone());
        match serde_json::from_str::<Value>(&raw) {
            Ok(mut v) => {
                for preset in v["presets"].as_array_mut().into_iter().flatten() {
                    let favorites: Vec<Value> = preset["favorites"].as_array().into_iter().flatten().filter_map(Value::as_str).filter_map(native_tool).map(|t| json!(t)).collect();
                    if preset.get("favorites").is_some() {
                        preset["favorites"] = Value::Array(favorites);
                    }
                    state(&mut preset["state"], &mut shared, &mut losses, None);
                }
                out.files.insert(LAYOUTS_KEY.into(), v.to_string());
            }
            Err(_) => {
                broken.insert(layouts_key.clone());
            }
        }
    }

    // What the whole app shares.
    if let Some(v) = parse(files, "vela-desktop-favorites-mode", &mut broken) {
        doc.rest.insert("favoritesMode".into(), v);
    }
    if let Some(v) = parse(files, "vela-desktop-shortcuts", &mut broken) {
        let mut kept = Map::new();
        for (id, keys) in object(&v) {
            if COMMANDS.iter().any(|c| c.id == id) {
                kept.insert(id, keys);
            } else {
                losses.add("shortcut", id);
            }
        }
        doc.rest.insert("shortcuts".into(), Value::Object(kept));
    }
    if !shared.symbols.is_empty() {
        doc.rest.insert("favoriteSymbols".into(), json!(shared.symbols));
    }
    if !shared.indicators.is_empty() {
        doc.rest.insert("indicatorFavorites".into(), json!(shared.indicators));
    }
    if !shared.timeframes.is_empty() {
        doc.rest.insert("timeframeFavorites".into(), json!(shared.timeframes));
    }
    if !shared.templates.is_empty() {
        doc.rest.insert("indicatorTemplates".into(), Value::Object(std::mem::take(&mut shared.templates)));
    }
    if has_tabs || !doc.rest.is_empty() {
        out.files.insert(WORKSPACE_KEY.into(), doc.save());
    }

    // Drawings: the symbol's file is the truth; charts only fill in symbols that have none.
    let mut symbols: BTreeMap<String, Vec<Value>> = BTreeMap::new();
    for key in files.keys().filter(|k| k.starts_with(DRAWINGS)) {
        let (Some(symbol), Some(v)) = (symbol_of(key), parse(files, key, &mut broken)) else {
            broken.insert(key.clone());
            continue;
        };
        symbols.insert(symbol, zentra_workspace::drawings::list(Some(&v)));
    }
    let with_file: BTreeSet<String> = symbols.keys().cloned().collect();
    for (symbol, d) in chart_drawings {
        let list = symbols.entry(symbol.clone()).or_default();
        if list.iter().any(|o| o["id"] == d["id"]) {
            continue;
        }
        if with_file.contains(&symbol) {
            // Removed since that tab was saved, or never joined: not brought back.
            losses.add("tab_drawing", symbol);
        } else {
            list.push(d);
        }
    }
    let mut count = 0;
    for (symbol, list) in symbols {
        let list: Vec<Value> = list.iter().map(|d| drawing(d, &mut losses)).collect();
        count += list.len() as u32;
        out.files.insert(file_key(&symbol), json!({ "version": 1, "symbol": symbol, "drawings": list }).to_string());
    }
    shared.settings.favourites = std::mem::take(&mut shared.favorites);
    if shared.settings != Settings::default() {
        match serde_json::to_string(&shared.settings) {
            Ok(s) => drop(out.files.insert("native-drawing-settings".into(), s)),
            Err(_) => losses.add("setting", "drawing tools"),
        }
    }

    // The same form in both apps. Strategies come stopped.
    for key in SAME {
        let Some(v) = parse(files, key, &mut broken) else {
            // A damaged one is still copied: the app keeps it aside before writing over it.
            if let Some(raw) = files.get(key) {
                out.files.insert(key.into(), raw.clone());
            }
            continue;
        };
        let mut raw = files[key].clone();
        if key == "zentra.strategies" {
            let mut v = v;
            for link in v["links"].as_array_mut().into_iter().flatten() {
                link["stopped"] = json!("imported");
            }
            raw = v.to_string();
        }
        out.files.insert(key.into(), raw);
    }
    if let Some(runs) = parse(files, "zentra.algo.live", &mut broken) {
        for _ in runs.as_array().into_iter().flatten() {
            losses.add("live_run", "zentra.algo.live");
        }
    }
    let handled = |k: &str| {
        k == MAIN || k == tabs_key || k == layouts_key || k.starts_with(&format!("{MAIN}-tab-")) || k.starts_with(DRAWINGS)
            || SAME.contains(&k) || matches!(k, "zentra.settings" | "zentra.algo.live" | "vela-desktop-favorites-mode" | "vela-desktop-shortcuts")
    };
    for key in files.keys().filter(|k| !handled(k)) {
        losses.add("key", key.as_str());
    }

    out.report = Report {
        lost: losses.0.into_iter().map(|((k, n), c)| (k, n, c)).collect(),
        broken: broken.into_iter().collect(),
        web: WEB_ONLY.iter().filter(|k| !files.contains_key(**k)).map(|k| k.to_string()).collect(),
        charts: out_charts,
        drawings: count,
        journal: false,
    };
    out
}

// ---- folders ----

/// Whether `old` holds anything to import.
pub fn has_data(old: &Path) -> bool {
    old.join("presets").is_dir() || old.join("journal").join("journal.json").is_file() || old.join("journal").join("journal.db").is_file()
}

/// Whether the native folder has never saved anything of its own.
pub fn is_new(native: &Path) -> bool {
    !native.join("presets").join(format!("{WORKSPACE_KEY}.json")).exists() && !native.join("journal").join("journal.json").exists()
}

/// The old preset texts by key. A file that cannot be read stops the import.
fn read_presets(old: &Path) -> Result<BTreeMap<String, String>, String> {
    let mut out = BTreeMap::new();
    let dir = old.join("presets");
    let entries = match fs::read_dir(&dir) {
        Ok(e) => e,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(out),
        Err(e) => return Err(format!("presets: {e}")),
    };
    for entry in entries {
        let path = entry.map_err(|e| e.to_string())?.path();
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or_default().to_string();
        let Some(key) = name.strip_suffix(".json").filter(|k| !k.starts_with('.')) else { continue };
        out.insert(key.to_string(), fs::read_to_string(&path).map_err(|e| format!("{name}: {e}"))?);
    }
    Ok(out)
}

/// Copies the files of `from` (and of its folders) over `to`.
fn copy(from: &Path, to: &Path) -> Result<(), String> {
    let entries = match fs::read_dir(from) {
        Ok(e) => e,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e.to_string()),
    };
    fs::create_dir_all(to).map_err(|e| e.to_string())?;
    for entry in entries {
        let entry = entry.map_err(|e| e.to_string())?;
        let target = to.join(entry.file_name());
        if entry.path().is_dir() {
            copy(&entry.path(), &target)?;
        } else {
            fs::copy(entry.path(), &target).map_err(|e| format!("{}: {e}", entry.file_name().to_string_lossy()))?;
        }
    }
    Ok(())
}

/// `2026-12-23_14-03-09` (UTC).
pub fn stamp(now_ms: i64) -> String {
    let secs = now_ms.div_euclid(1000);
    let (y, m, d) = zentra_journal::time::civil_from_days(secs.div_euclid(86_400));
    let t = secs.rem_euclid(86_400);
    format!("{y:04}-{m:02}-{d:02}_{:02}-{:02}-{:02}", t / 3600, t / 60 % 60, t % 60)
}

/// A dated copy of the native data; `None` when there is none yet.
pub fn backup(native: &Path, now_ms: i64) -> Result<Option<std::path::PathBuf>, String> {
    if !native.join("presets").exists() && !native.join("journal").exists() {
        return Ok(None);
    }
    let base = native.join("backups").join(stamp(now_ms));
    let mut to = base.clone();
    for n in 2.. {
        if !to.exists() {
            break;
        }
        to = base.with_file_name(format!("{}-{n}", stamp(now_ms)));
    }
    for sub in ["presets", "journal"] {
        copy(&native.join(sub), &to.join(sub))?;
    }
    Ok(Some(to))
}

fn discard(native: &Path) {
    let _ = fs::remove_file(native.join(READY));
    let _ = fs::remove_dir_all(native.join(STAGING));
}

/// Reads and converts `old` and builds the native data as it will be, beside the present one.
pub fn stage(old: &Path, native: &Path) -> Result<Report, String> {
    discard(native);
    let files = read_presets(old)?;
    let journal = old.join("journal");
    let has_journal = journal.join("journal.json").is_file() || journal.join("journal.db").is_file();
    let mut converted = convert(&files);
    converted.report.journal = has_journal;
    let staging = native.join(STAGING);
    let built = (|| {
        copy(&native.join("presets"), &staging.join("presets"))?;
        let presets = zentra_backend::storage::PresetStore::new(&staging);
        for (key, value) in &converted.files {
            presets.write(key, value)?;
        }
        if has_journal {
            // Today's journal as a whole: its file, or the older database, and the pictures.
            let to = staging.join("journal");
            fs::create_dir_all(&to).map_err(|e| e.to_string())?;
            for name in ["journal.json", "journal.db", "journal.db-wal"] {
                if journal.join(name).is_file() {
                    fs::copy(journal.join(name), to.join(name)).map_err(|e| format!("{name}: {e}"))?;
                }
            }
            copy(&native.join("journal").join("shots"), &to.join("shots"))?;
            copy(&journal.join("shots"), &to.join("shots"))?;
        }
        let save = |name: &str, text: String| atomic_write(&staging.join(name), text.as_bytes()).map_err(|e| e.to_string());
        save(REPORT_FILE, serde_json::to_string_pretty(&converted.report).map_err(|e| e.to_string())?)?;
        save(KEPT_FILE, serde_json::to_string(&files).map_err(|e| e.to_string())?)?;
        atomic_write(&native.join(READY), b"ready\n").map_err(|e| e.to_string())
    })();
    match built {
        Ok(()) => Ok(converted.report),
        Err(e) => {
            discard(native);
            Err(e)
        }
    }
}

/// Moves a finished import into place. Call before anything opens the data; safe to repeat after
/// a crash. What it replaces is kept under `backups`.
pub fn apply_pending(native: &Path, now_ms: i64) -> Result<bool, String> {
    if !native.join(READY).exists() {
        // A staging folder without the mark was never finished.
        let _ = fs::remove_dir_all(native.join(STAGING));
        return Ok(false);
    }
    let staging = native.join(STAGING);
    let kept = native.join("backups").join(format!("{}-replaced", stamp(now_ms)));
    let mut moved = Vec::new();
    for sub in ["presets", "journal"] {
        let (new, live, old) = (staging.join(sub), native.join(sub), kept.join(sub));
        if !new.exists() {
            continue;
        }
        let step = (|| {
            if live.exists() {
                fs::create_dir_all(&kept)?;
                fs::rename(&live, &old)?;
            }
            fs::rename(&new, &live).inspect_err(|_| {
                let _ = fs::rename(&old, &live);
            })
        })();
        if let Err(e) = step {
            for (live, old, new) in moved.into_iter().rev() {
                let _ = fs::rename(&live, &new).and_then(|()| fs::rename(&old, &live));
            }
            discard(native);
            return Err(e.to_string());
        }
        moved.push((live, old, new));
    }
    for name in [REPORT_FILE, KEPT_FILE] {
        let _ = fs::rename(staging.join(name), native.join(name));
    }
    discard(native);
    Ok(true)
}

#[cfg(test)]
#[path = "old_data_test.rs"]
mod tests;
