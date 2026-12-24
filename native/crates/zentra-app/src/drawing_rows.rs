//! What each tool's dialog lists, as data. `describe` reads it back the way the reference
//! forms are read, for the test over all of them.

use serde_json::{Value, json};
use zentra_drawings::tools::{TIME_LEVELS, default_levels};
use zentra_drawings::{Drawing, DrawingStyle, Group, Tool};

use super::super::i18n::msg;
use super::Tab;

pub type Options = Vec<(Value, &'static str)>;

/// What the line button changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Parts {
    /// Colour, width and dash.
    All,
    /// Width and dash: the levels carry the colours.
    Bare,
    Colour,
    /// Colour and dash of one level of a volume profile.
    Level,
    /// Colour and a broad width typed as a number.
    Marker,
}

/// One row of a dialog tab.
#[derive(Debug, Clone)]
pub enum Row {
    Heading(&'static str),
    /// The rows after it are a block of their own.
    Divider,
    /// One button for the line, with the arrowheads the tool offers: `(key, on by default, tip)`.
    Line { parts: Parts, arrows: Vec<(&'static str, bool, &'static str)> },
    Extend,
    Check { label: &'static str, key: &'static str, default: bool },
    /// One or two colour buttons behind one label.
    Color { label: &'static str, keys: Vec<&'static str> },
    /// A switch with the colour of what it shows beside it.
    CheckColor { label: &'static str, key: &'static str, default: bool, color: &'static str },
    Midline,
    Pick { label: &'static str, key: &'static str, options: Options, default: Value, segmented: bool },
    Number { label: &'static str, key: &'static str, default: f64 },
    /// Small switches in one block: `(key, label, default)`.
    Toggles { label: &'static str, items: Vec<(&'static str, &'static str, bool)> },
    Presets,
    Levels,
    TimeLevels,
    /// Colour, size, bold, italic and the text itself.
    Text { label: Option<&'static str>, styled: bool, typed: bool },
    Stats,
}

fn check(label: &'static str, key: &'static str, default: bool) -> Row {
    Row::Check { label, key, default }
}
fn color(label: &'static str, key: &'static str) -> Row {
    Row::Color { label, keys: vec![key] }
}
fn pick(label: &'static str, key: &'static str, default: &str, options: &[(&str, &'static str)]) -> Row {
    Row::Pick { label, key, options: options.iter().map(|&(v, l)| (json!(v), l)).collect(), default: json!(default), segmented: false }
}
fn seg(label: &'static str, key: &'static str, default: &str, options: &[(&str, &'static str)]) -> Row {
    match pick(label, key, default, options) {
        Row::Pick { label, key, options, default, .. } => Row::Pick { label, key, options, default, segmented: true },
        other => other,
    }
}
fn number(label: &'static str, key: &'static str, default: f64) -> Row {
    Row::Number { label, key, default }
}

pub fn is_position(id: &str) -> bool {
    matches!(id, "position" | "shortposition")
}

fn is_profile(id: &str) -> bool {
    matches!(id, "anchored-vp" | "fixed-range-vp")
}

fn line(parts: Parts) -> Row {
    Row::Line { parts, arrows: Vec::new() }
}

fn arrows(list: &[(&'static str, bool, &'static str)]) -> Row {
    Row::Line { parts: Parts::All, arrows: list.to_vec() }
}

fn dash_options() -> [(&'static str, &'static str); 3] {
    [
        ("solid", msg("drawing.option.solid", "Solid")),
        ("dashed", msg("drawing.option.dashed", "Dashed")),
        ("dotted", msg("drawing.option.dotted", "Dotted")),
    ]
}

fn size_steps(label: &'static str, key: &'static str) -> Row {
    let steps = [
        ("small", msg("drawing.option.small", "Small")),
        ("normal", msg("drawing.option.normal", "Normal")),
        ("large", msg("drawing.option.large", "Large")),
        ("huge", msg("drawing.option.huge", "Huge")),
    ];
    seg(label, key, if key == "numbersSize" { "small" } else { "normal" }, &steps)
}

fn until(last: (&'static str, &'static str)) -> Vec<(&'static str, &'static str)> {
    vec![
        ("tested", msg("drawing.until.tested", "Until tested")),
        ("half", msg("drawing.until.half", "Until 50%")),
        last,
        ("always", msg("drawing.until.always", "Always")),
    ]
}

fn extend_right(default: &str, options: &[(&str, &'static str)]) -> Row {
    pick(msg("drawing.settings.extendRight", "Extend right"), "until", default, options)
}

fn fib_rows(id: &str) -> Vec<Row> {
    let mut rows = vec![line(Parts::Bare)];
    let with_show = matches!(id, "fib-retracement" | "fib-ext");
    if with_show {
        rows.push(Row::Extend);
    }
    rows.push(Row::Divider);
    rows.push(Row::Heading(msg("drawing.section.levels", "Levels")));
    if id == "fib-retracement" {
        rows.push(Row::Presets);
    }
    rows.push(Row::Levels);
    if with_show {
        let mut items = vec![
            ("showRatios", msg("drawing.fib.ratios", "Ratios"), true),
            ("showPrices", msg("drawing.fib.prices", "Prices"), true),
            ("background", msg("drawing.fib.background", "Background"), true),
        ];
        if id == "fib-retracement" {
            items.push(("reverse", msg("drawing.fib.reverse", "Reverse"), false));
        }
        rows.push(Row::Toggles { label: msg("drawing.fib.show", "Show"), items });
        rows.push(seg(msg("drawing.fib.labelSide", "Label side"), "labelSide", "left", &[
            ("left", msg("drawing.trendline.statsLeft", "Left")),
            ("right", msg("drawing.trendline.statsRight", "Right")),
        ]));
    }
    if id == "fib-retracement" {
        rows.push(check(msg("drawing.fib.logScale", "Fib levels based on log scale"), "logScale", false));
    }
    rows.push(Row::Divider);
    if id == "fib-retracement" {
        rows.push(check(msg("drawing.fib.trendLine", "Trend line"), "trendLine", true));
    }
    rows.push(size_steps(msg("drawing.fib.numbers", "Numbers"), "numbersSize"));
    rows.push(size_steps(msg("drawing.fib.labels", "Labels"), "labelsSize"));
    rows
}

fn gann_box_rows() -> Vec<Row> {
    let mut rows = vec![line(Parts::Bare), Row::Divider, Row::Heading(msg("drawing.section.levels", "Levels")), Row::Levels, Row::Divider, Row::TimeLevels];
    rows.extend([
        check(msg("drawing.gann.leftLabels", "Left labels"), "leftLabels", true),
        check(msg("drawing.gann.rightLabels", "Right labels"), "rightLabels", true),
        check(msg("drawing.gann.topLabels", "Top labels"), "topLabels", true),
        check(msg("drawing.gann.bottomLabels", "Bottom labels"), "bottomLabels", true),
        check(msg("drawing.gann.angles", "Angles"), "angles", false),
        size_steps(msg("drawing.fib.numbers", "Numbers"), "numbersSize"),
        size_steps(msg("drawing.fib.labels", "Labels"), "labelsSize"),
    ]);
    rows
}

fn profile_style(id: &str) -> Vec<Row> {
    let anchored = id == "anchored-vp";
    let placement = [("left", msg("drawing.trendline.statsLeft", "Left")), ("right", msg("drawing.trendline.statsRight", "Right"))];
    let level = |label, key, color| Row::CheckColor { label, key, default: matches!(key, "showPoc" | "showVah" | "showVal"), color };
    vec![
        check(msg("drawing.profile.show", "Volume profile"), "showProfile", true),
        number(msg("drawing.profile.width", "Width %"), "widthPct", 30.0),
        pick(msg("drawing.profile.placement", "Placement"), "placement", if anchored { "right" } else { "left" }, &placement),
        Row::Color { label: msg("drawing.profile.upDown", "Up/Down"), keys: vec!["profitColor", "stopColor"] },
        Row::Color { label: msg("drawing.profile.valueArea", "Value area"), keys: vec!["vaUpColor", "vaDownColor"] },
        check(msg("drawing.profile.values", "Values"), "showValues", false),
        level(msg("drawing.profile.poc", "POC"), "showPoc", "pocColor"),
        level(msg("drawing.profile.vah", "VAH"), "showVah", "vahColor"),
        level(msg("drawing.profile.val", "VAL"), "showVal", "valColor"),
        level(msg("drawing.profile.developingPoc", "Developing POC"), "showDevelopingPoc", "developingPocColor"),
        level(msg("drawing.profile.developingVa", "Developing VA"), "showDevelopingVa", "developingVaColor"),
        check(msg("drawing.profile.priceLabels", "Labels on price scale"), "priceLabels", anchored),
    ]
}

/// The rows of the Inputs tab.
pub fn input_rows(id: &str) -> Vec<Row> {
    if is_profile(id) {
        return vec![
            number(msg("drawing.profile.rows", "Row size"), "vpRows", if id == "anchored-vp" { 400.0 } else { 24.0 }),
            pick(msg("drawing.profile.volume", "Volume"), "volumeMode", "updown", &[
                ("updown", msg("drawing.profile.upDown", "Up/Down")),
                ("total", msg("drawing.profile.total", "Total")),
                ("delta", msg("drawing.profile.delta", "Delta")),
            ]),
            number(msg("drawing.profile.valueAreaPct", "Value area %"), "valueAreaPct", 70.0),
        ];
    }
    let precision: Vec<(Value, &'static str)> = std::iter::once((json!("default"), msg("drawing.position.qtyDefault", "Default")))
        .chain(["0", "1", "2", "3", "4", "5", "6", "7", "8"].map(|v| (json!(v), v)))
        .collect();
    vec![
        Row::Heading(msg("drawing.section.levels", "Levels")),
        number(msg("drawing.section.entryPrice", "Entry price"), "entry", 0.0),
        number(msg("drawing.section.takeProfit", "Take profit"), "target", 0.0),
        number(msg("drawing.section.takeProfitTicks", "Take profit ticks"), "targetTicks", 0.0),
        number(msg("drawing.section.stopLoss", "Stop loss"), "stop", 0.0),
        number(msg("drawing.section.stopLossTicks", "Stop loss ticks"), "stopTicks", 0.0),
        Row::Heading(msg("drawing.section.sizing", "Sizing")),
        number(msg("drawing.position.accountSize", "Account size"), "accountSize", 1000.0),
        number(msg("drawing.position.lotSize", "Lot size"), "lotSize", 1.0),
        number(msg("drawing.position.risk", "Risk"), "riskPercent", 25.0),
        Row::Pick { label: msg("drawing.position.qtyPrecision", "Qty precision"), key: "qtyPrecision", options: precision, default: json!("default"), segmented: false },
    ]
}

pub fn style_rows(t: &Tool) -> Vec<Row> {
    let id = t.id;
    let dashes = dash_options();
    let fill = color(msg("drawing.settings.fill", "Fill"), "fillColor");
    let start = msg("drawing.settings.startArrow", "Start arrow");
    let end = msg("drawing.settings.endArrow", "End arrow");
    let mach = || number(msg("drawing.sonic.mach", "Mach number"), "mach", 2.0);
    let waves = || number(msg("drawing.sonic.waves", "Waves"), "waves", 6.0);
    let text_color = color(msg("drawing.bar.textColor", "Text color"), "textColor");
    let sides = || {
        vec![
            color(msg("drawing.zone.bullish", "Bullish"), "profitColor"),
            color(msg("drawing.zone.bearish", "Bearish"), "stopColor"),
        ]
    };
    match id {
        "trendline" => vec![
            arrows(&[("arrowRight", false, msg("drawing.settings.arrow", "Arrow"))]),
            Row::Extend,
            Row::Divider,
            check(msg("drawing.trendline.middlePoint", "Middle point"), "middlePoint", false),
            check(msg("drawing.trendline.priceLabels", "Price labels"), "priceLabels", false),
            check(msg("drawing.trendline.statPrice", "Price range"), "statPrice", false),
            check(msg("drawing.trendline.statPercent", "Percent change"), "statPercent", false),
            check(msg("drawing.trendline.statBars", "Bars range"), "statBars", false),
            check(msg("drawing.trendline.statTime", "Date/time range"), "statTime", false),
            check(msg("drawing.trendline.statAngle", "Angle"), "statAngle", false),
            pick(msg("drawing.trendline.statsPosition", "Stats position"), "statsPosition", "right", &[
                ("left", msg("drawing.trendline.statsLeft", "Left")),
                ("center", msg("drawing.trendline.statsCenter", "Center")),
                ("right", msg("drawing.trendline.statsRight", "Right")),
            ]),
            check(msg("drawing.trendline.alwaysShowStats", "Always show stats"), "alwaysShowStats", false),
        ],
        "hline" => vec![line(Parts::All), Row::Divider, check(msg("drawing.settings.showPrice", "Show price"), "showPrices", true)],
        "vline" => vec![line(Parts::All), Row::Divider, check(msg("drawing.settings.showDate", "Show date"), "showDate", true)],
        "path" => vec![arrows(&[("arrowLeft", false, start), ("arrowRight", true, end)])],
        "arrow-line" => vec![arrows(&[("arrowLeft", false, start), ("arrowRight", true, end)])],
        "brush" => vec![arrows(&[("arrowLeft", false, start), ("arrowRight", false, end)])],
        "rect" => vec![line(Parts::All), Row::Extend, fill, Row::Divider, Row::Midline],
        "regression-trend" => {
            let part = |label, key| color(label, key);
            vec![
                part(msg("drawing.regression.midColor", "Midline color"), "midColor"),
                seg(msg("drawing.regression.midStyle", "Midline style"), "midStyle", "solid", &dashes),
                part(msg("drawing.regression.upperColor", "Upper line color"), "upperColor"),
                seg(msg("drawing.regression.upperStyle", "Upper line style"), "upperStyle", "solid", &dashes),
                part(msg("drawing.regression.lowerColor", "Lower line color"), "lowerColor"),
                seg(msg("drawing.regression.lowerStyle", "Lower line style"), "lowerStyle", "solid", &dashes),
                part(msg("drawing.regression.upperFill", "Upper fill"), "upperFill"),
                part(msg("drawing.regression.lowerFill", "Lower fill"), "lowerFill"),
                check(msg("drawing.regression.showR2", "Show R²"), "showR2", true),
            ]
        }
        "anchored-vwap" => vec![
            color(msg("drawing.vwap.color", "VWAP color"), "color"),
            seg(msg("drawing.vwap.style", "VWAP style"), "lineStyle", "solid", &dashes),
            number(msg("drawing.vwap.multiplier", "Band multiplier"), "multiplier", 1.0),
            color(msg("drawing.vwap.upper", "Upper band color"), "upperColor"),
            color(msg("drawing.vwap.lower", "Lower band color"), "lowerColor"),
            color(msg("drawing.vwap.fill", "Band fill"), "bandFill"),
        ],
        "anchored-vp" | "fixed-range-vp" => profile_style(id),
        "gann-box" => gann_box_rows(),
        "fib-spiral" => vec![line(Parts::All)],
        _ if default_levels(id).is_some() => fib_rows(id),
        "sonic" | "supersonic" | "golden-sonic" | "golden-supersonic" => {
            let mut rows = vec![
                line(Parts::All),
                Row::Divider,
                Row::Heading(msg("drawing.section.levels", "Levels")),
                check(msg("drawing.fib.ratios", "Ratios"), "ratios", true),
                Row::Levels,
            ];
            if !id.starts_with("golden-sonic") {
                rows.push(Row::Divider);
            }
            if id.ends_with("supersonic") {
                rows.push(mach());
            }
            if matches!(id, "sonic" | "supersonic") {
                rows.push(waves());
            }
            rows
        }
        "dedekind" => vec![line(Parts::All), Row::Divider, number(msg("drawing.bar.maxCurvature", "Max curvature"), "maxCurvature", 24.0)],
        "magnifier" => vec![
            line(Parts::All),
            Row::Divider,
            pick(msg("drawing.magnifier.timeframe", "Timeframe"), "timeframe", "auto", &[]),
            color(msg("drawing.bar.upCandles", "Up candles"), "profitColor"),
            color(msg("drawing.bar.downCandles", "Down candles"), "stopColor"),
        ],
        "icon" | "flag-mark" => vec![
            line(Parts::Colour),
            Row::Divider,
            pick(msg("drawing.bar.icon", "Icon"), "icon", if id == "icon" { "star" } else { "flag" }, &[]),
            pick(msg("drawing.icon.size", "Size"), "size", "normal", &[]),
        ],
        "fvg" => {
            let mut rows = vec![extend_right("filled", &until(("filled", msg("drawing.until.filled", "Until filled"))))];
            rows.extend(sides());
            rows.extend([
                check(msg("drawing.zone.midline", "Midline"), "midline", true),
                check(msg("drawing.zone.border", "Border"), "border", false),
                check(msg("drawing.zone.fade", "Fade at end"), "fade", true),
                check(msg("drawing.zone.inverse", "Flip on close"), "inverse", false),
            ]);
            rows
        }
        "order-block" => {
            let mut rows = vec![
                pick(msg("drawing.zone.zone", "Zone"), "zone", "body", &[
                    ("body", msg("drawing.zone.body", "Body")),
                    ("wick", msg("drawing.zone.wick", "Full range")),
                ]),
                extend_right("broken", &until(("broken", msg("drawing.until.broken", "Until broken")))),
            ];
            rows.extend(sides());
            rows.extend([
                check(msg("drawing.zone.midline", "Midline"), "midline", true),
                check(msg("drawing.zone.border", "Border"), "border", true),
                check(msg("drawing.zone.fade", "Fade at end"), "fade", true),
                check(msg("drawing.zone.breaker", "Breaker"), "breaker", true),
            ]);
            rows
        }
        "liquidity" => vec![
            line(Parts::All),
            Row::Divider,
            extend_right("swept", &[
                ("swept", msg("drawing.until.swept", "Until swept")),
                ("broken", msg("drawing.until.broken", "Until broken")),
                ("always", msg("drawing.until.always", "Always")),
            ]),
            check(msg("drawing.zone.markSweep", "Mark sweep"), "markSweep", true),
        ],
        "date-price-range" => vec![
            line(Parts::Bare),
            Row::Text { label: Some(msg("drawing.bar.text", "Text")), styled: false, typed: false },
            Row::Divider,
            check(msg("drawing.settings.showPrice", "Show price"), "showPrice", true),
            check(msg("drawing.settings.showDate", "Show date"), "showDate", true),
        ],
        "position" | "shortposition" => vec![
            Row::Text { label: Some(msg("drawing.bar.text", "Text")), styled: false, typed: false },
            Row::Divider,
            Row::Stats,
            check(msg("drawing.position.compact", "Compact stats mode"), "compact", false),
            check(msg("drawing.trendline.alwaysShowStats", "Always show stats"), "alwaysShowStats", false),
            check(msg("drawing.trendline.priceLabels", "Price labels"), "priceLabels", true),
            color(msg("drawing.bar.profitZone", "Profit zone"), "profitColor"),
            color(msg("drawing.bar.lossZone", "Loss zone"), "stopColor"),
        ],
        "text" => vec![Row::Text { label: None, styled: true, typed: true }],
        "callout" | "comment" | "note" | "signpost" => vec![Row::Text { label: None, styled: true, typed: true }, Row::Divider, line(Parts::All), fill],
        "price-label" | "price-note" => vec![
            line(Parts::All),
            fill,
            Row::Text { label: Some(msg("drawing.bar.text", "Text")), styled: true, typed: false },
        ],
        _ => {
            let _ = text_color;
            // Lines, channels, pitchforks, patterns and shapes: one line button, and a fill
            // where the reference has one.
            let filled = t.fields & zentra_drawings::tools::FILL != 0 && t.group != Group::Pitchforks || matches!(id, "arc" | "curve");
            let mut rows = vec![line(match id {
                "arrow-up" | "arrow-down" => Parts::Colour,
                "highlighter" => Parts::Marker,
                "price-range" | "date-range" => Parts::Bare,
                _ => Parts::All,
            })];
            if filled {
                rows.push(fill);
            }
            rows
        }
    }
}

/// The tools whose dialog has a Text tab.
fn has_text_tab(t: &Tool) -> bool {
    let id = t.id;
    match t.group {
        Group::Lines | Group::Channels | Group::Pitchforks | Group::Shapes => id != "regression-trend",
        Group::Geometry | Group::Icons => true,
        _ => matches!(
            id,
            "fib-spiral" | "arrow-line" | "arrow-up" | "arrow-down" | "brush" | "price-label" | "price-note" | "date-price-range"
        ) || is_position(id),
    }
}

pub fn tabs(tool_id: &str) -> Vec<Tab> {
    let Some(t) = zentra_drawings::tool(tool_id) else { return vec![Tab::Visibility] };
    let mut out = Vec::new();
    if is_position(t.id) || is_profile(t.id) {
        out.push(Tab::Inputs);
    }
    out.push(Tab::Style);
    if has_text_tab(t) {
        out.push(Tab::Text);
    }
    if !is_position(t.id) && !matches!(t.id, "vline" | "brush" | "highlighter") {
        out.push(Tab::Coordinates);
    }
    out.push(Tab::Visibility);
    out
}

/// What a control shows: the drawing's own value, else the default.
pub fn value_of(style: &DrawingStyle, key: &str) -> Option<Value> {
    let v = serde_json::to_value(style).ok()?;
    v.get(key).cloned()
}

pub fn flag_of(style: &DrawingStyle, key: &str, default: bool) -> bool {
    value_of(style, key).and_then(|v| v.as_bool()).unwrap_or(default)
}

pub fn levels_of(d: &Drawing) -> Vec<zentra_drawings::Level> {
    let own = d.style.levels.clone().filter(|l| !l.is_empty());
    own.or_else(|| default_levels(&d.tool)).or_else(|| zentra_drawings::tools::default_style(&d.tool).levels).unwrap_or_default()
}

/// How many circles of a sonic are on.
pub fn waves_of(d: &Drawing) -> usize {
    levels_of(d).iter().filter(|l| l.visible != Some(false)).count()
}

pub fn time_levels_of(style: &DrawingStyle) -> Vec<f64> {
    style.extra.get("timeLevels").and_then(Value::as_array).map_or(TIME_LEVELS.to_vec(), |a| a.iter().filter_map(Value::as_f64).collect())
}

/// The rows as the reference forms read: labels, switch states, chosen values.
#[cfg(test)]
pub fn describe(d: &Drawing, rows: &[Row]) -> Vec<String> {
    let s = &d.style;
    let mut out = Vec::new();
    for row in rows {
        match row {
            Row::Heading(l) => out.push(l.to_string()),
            Row::Divider | Row::Presets => {}
            Row::Line { .. } => out.push("Line".into()),
            Row::Extend => out.extend(["Extend".into(), "Don't extend".into()]),
            Row::Check { label, key, default } | Row::CheckColor { label, key, default, .. } => {
                out.push(format!("{label}={}", flag_of(s, key, *default)));
            }
            Row::Color { label, .. } => out.push(label.to_string()),
            Row::Midline => out.push(format!("Middle line={}", flag_of(s, "showMidline", false))),
            Row::Pick { label, key, options, default, segmented } => {
                out.push(label.to_string());
                if matches!(*key, "timeframe" | "icon" | "size") {
                    out.push(match *key {
                        "timeframe" => "Auto".into(),
                        "icon" if d.tool == "icon" => "★".into(),
                        "icon" => "⚑".into(),
                        _ => "normal".into(),
                    });
                } else if !segmented {
                    let now = value_of(s, key).unwrap_or_else(|| default.clone());
                    out.push(options.iter().find(|o| o.0 == now).map_or("?", |o| o.1).to_string());
                }
            }
            Row::Number { label, key, default } => {
                out.push(label.to_string());
                if !matches!(*key, "entry" | "stop" | "target") {
                    let v = value_of(s, key).and_then(|v| v.as_f64()).unwrap_or(*default);
                    out.push(v.to_string());
                }
                if *key == "riskPercent" {
                    out.push("%".into());
                }
            }
            Row::Toggles { label, .. } => out.push(label.to_string()),
            Row::Levels => {
                let list: Vec<String> = levels_of(d)
                    .iter()
                    .map(|l| format!("{}{}", if l.visible != Some(false) { '+' } else { '-' }, (l.value * 1000.0).round() / 1000.0))
                    .collect();
                out.push(format!("LEVELS {}", list.join(",")));
            }
            Row::TimeLevels => {
                let on = time_levels_of(s);
                out.extend(levels_of(d).iter().map(|l| format!("Time level {}={}", l.value, on.contains(&l.value))));
            }
            Row::Text { label, .. } => {
                out.extend(label.map(str::to_string));
                let normal = zentra_drawings::tools::default_style(&d.tool).font_size;
                out.push(match s.font_size.filter(|v| Some(*v) != normal) {
                    Some(v) => v.to_string(),
                    None if matches!(d.tool.as_str(), "text" | "price-label") => normal.unwrap_or(14.0).to_string(),
                    None => "Normal".into(),
                });
            }
            Row::Stats => out.extend(["Stats".into(), "All".into()]),
        }
    }
    out
}
