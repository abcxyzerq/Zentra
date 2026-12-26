//! The four pages of the Settings dialog. Rows are placed by fixed heights, so that they land
//! where today's app has them.

use iced::widget::{Column, Row, Space, column, container, row, scrollable, text};
use iced::{Alignment, Color, Element, Length, Padding, Pixels};
use serde_json::{Value, json};
use zentra_chart::{ChartPalette, Style, id_of, parse_hex_color, split, with_alpha};
use zentra_core::{ChartType, PriceScaleMode};
use zentra_trading::settings::{CLOSED_TRADE_DAYS, LineValues, SOUNDS};
use zentra_workspace::shortcuts::COMMANDS;

use crate::icons::button::button;
use crate::i18n::{LANGUAGES, msg};
use crate::icons::controls::{self, popover, popover_end};
use crate::state::agent_app::AgentMsg;
use crate::icons::glyphs::{self, glyph};
use crate::state::cell::{animated, paint_config};
use crate::state::colour_app::Colours;
use super::colour_picker::color_picker;
use super::style_card::style_card;
use crate::state::dialogs::DialogMsg;
use crate::state::import_app::ImportMsg;
use crate::state::prefs::{BARS, DEFAULT_MARGIN, PrefMsg, Prefs, command_label};
use crate::state::trade_app::DisplayKey;
use crate::state::{App, Message, chart_type_label};

/// Height of the part above the footer when it scrolls.
const PAGE: f32 = 529.0;

/// The dialog's width on each page.
pub fn width(d: &Prefs) -> f32 {
    match d.tab {
        2 => 564.0,
        3 => 698.0,
        _ => 560.0,
    }
}

fn hex(c: Color) -> String {
    let [r, g, b, a] = c.into_rgba8();
    if a == 255 { format!("#{r:02x}{g:02x}{b:02x}") } else { format!("#{r:02x}{g:02x}{b:02x}{a:02x}") }
}

fn pref(m: PrefMsg) -> Message {
    Message::Dialog(DialogMsg::Pref(m))
}

fn set(key: &'static str, value: Value) -> Message {
    pref(PrefMsg::Set(key, value))
}

fn display(key: DisplayKey, value: Value) -> Message {
    pref(PrefMsg::Display(key, value))
}

/// Widths of the label column, wider where Vietnamese needs it.
fn labels(app: &App, english: f32, other: f32) -> f32 {
    if app.language() == "en" { english } else { other }
}

fn words<'a>(content: impl text::IntoFragment<'a>, color: Color) -> iced::widget::Text<'a> {
    text(content).size(13).line_height(Pixels(16.0)).color(color)
}

fn heading<'a>(id: &'static str, english: &'static str, first: bool, p: ChartPalette) -> Element<'a, Message> {
    let line = container(controls::caption(msg(id, english), 11.0, controls::bold(), p.text_muted, 0.55)).height(22).id(format!("h:{english}"));
    // 16 between rows, and 24 more above a section.
    container(line).padding(Padding { top: if first { 0.0 } else { 24.0 }, ..Padding::ZERO }).into()
}

fn line<'a>(label: &'static str, column: f32, control: impl Into<Element<'a, Message>>, height: f32, p: ChartPalette) -> Element<'a, Message> {
    row![words(label, with_alpha(p.text, 0.85)).width(column), control.into()]
        .align_y(Alignment::Center)
        .height(Length::Fixed(height))
        .into()
}

/// An element the layout test asks for by name.
fn named<'a>(id: String, content: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
    container(content).id(id).into()
}

struct Select {
    key: &'static str,
    options: Vec<(Value, String)>,
    chosen: Value,
    width: f32,
}

fn select<'a>(d: &Prefs, s: Select, on: impl Fn(Value) -> Message, p: ChartPalette) -> Element<'a, Message> {
    let open = d.open == Some(s.key);
    let label = s.options.iter().find(|o| o.0 == s.chosen).map(|o| o.1.clone()).unwrap_or_default();
    let face = controls::select_face(&label, s.width, open, pref(PrefMsg::Open(s.key)), p);
    let list = open.then(|| {
        let options = s.options.into_iter().map(|(v, l)| (l, v == s.chosen, on(v))).collect();
        controls::select_list(options, s.width, p)
    });
    named(format!("sel:{}", s.key), popover(face, list, pref(PrefMsg::Close)))
}

fn choose(key: &'static str) -> impl Fn(Value) -> Message {
    move |v| pref(PrefMsg::Choose(key, v))
}

fn picker<'a>(d: &Prefs, key: &'static str, current: Color, own: &Colours, p: ChartPalette) -> Element<'a, Message> {
    let typed = d.typed.get("hex").cloned().unwrap_or_else(|| hex(current));
    color_picker(current, own, typed, move |v| set(key, json!(v)), |t| pref(PrefMsg::Typed("hex", t)), p)
}

struct Swatches<'a> {
    d: &'a Prefs,
    own: &'a Colours,
    p: ChartPalette,
}

impl<'a> Swatches<'a> {
    fn one(&self, key: &'static str, colour: Color, on: bool) -> Element<'a, Message> {
        let p = self.p;
        let shown = if on { colour } else { colour.scale_alpha(0.4) };
        let fill = container(Space::new().width(18).height(18))
            .style(move |_| container::Style { background: Some(shown.into()), border: iced::Border { radius: 2.0.into(), ..Default::default() }, ..Default::default() });
        let face = button(fill).padding(4).style(controls::face(p, None, p.text, p.strong, 4.0)).on_press(pref(PrefMsg::Open(key)));
        let list = (self.d.open == Some(key)).then(|| picker(self.d, key, colour, self.own, p));
        named(format!("sw:{key}"), popover_end(face, list, pref(PrefMsg::Close)))
    }
}

fn number<'a>(d: &Prefs, key: &'static str, saved: i64, unit: &'static str, p: ChartPalette) -> Element<'a, Message> {
    let typed = d.typed.get(key).cloned().unwrap_or_else(|| saved.to_string());
    let field = controls::field("", &typed, move |t| pref(PrefMsg::Typed(key, t)), p).line_height(Pixels(18.0)).width(100);
    row![named(format!("num:{key}"), field), words(unit, p.text_muted)].spacing(8).align_y(Alignment::Center).into()
}

fn check<'a>(on: bool, label: &'static str, message: Message, p: ChartPalette) -> Element<'a, Message> {
    controls::checkbox(on, label, Some(message), p)
}

pub fn view<'a>(d: &'a Prefs, app: &'a App, p: ChartPalette) -> Element<'a, Message> {
    let tabs = [
        msg("settings.appearance", "Appearance"),
        msg("settings.advanced", "Advanced"),
        msg("settings.trading", "Trading"),
        msg("settings.shortcuts", "Shortcuts"),
    ];
    let nav = tabs.into_iter().enumerate().fold(Column::new().spacing(2).width(153), |c, (i, label)| {
        let on = d.tab == i;
        let ink = if on { p.bright } else { p.text_muted };
        c.push(named(
            format!("tab:{i}"),
            button(container(text(label).size(13).font(controls::semibold())).center_y(Length::Fill))
                .width(Length::Fill)
                .height(34)
                .padding([0, 12])
                .style(controls::face(p, on.then_some(with_alpha(p.bright, 0.1)), ink, Color::TRANSPARENT, 6.0))
                .on_press(pref(PrefMsg::Tab(i))),
        ))
    });
    let (page, top) = match d.tab {
        0 => (appearance(d, app, p), 30.0),
        1 => (advanced(d, app, p), 30.0),
        2 => (trading(d, app, p), 7.0),
        _ => (shortcuts(d, app, p), 30.0),
    };
    // The trading page is only as high as its rows.
    let height = if d.tab == 2 { if app.trading.display.telegram { 505.0 } else { 455.0 } } else { PAGE };
    let split = container(Space::new().width(1).height(Length::Fill))
        .style(move |_| container::Style { background: Some(p.border.into()), ..Default::default() });
    let content = container(page.spacing(16)).padding(Padding { left: 18.0, right: 18.0, top, bottom: 14.0 });
    let middle = row![
        container(nav).padding(Padding { top: 10.0, left: 8.0, right: 8.0, bottom: 10.0 }).width(169),
        split,
        scrollable(content).id(crate::state::SETTINGS_PAGE).direction(controls::scrollbar()).style(controls::scroll_style(p)).width(Length::Fill).height(Length::Fill),
    ]
    .height(height);
    let reset = named("reset".into(), controls::outline_button(msg("settings.reset", "Reset defaults"), Some(pref(PrefMsg::Reset)), p));
    column![middle, container(reset).padding(Padding { top: 10.0, left: 14.0, right: 14.0, bottom: 10.0 })].into()
}

fn appearance<'a>(d: &'a Prefs, app: &'a App, p: ChartPalette) -> Column<'a, Message> {
    let config = app.chart_config();
    let mut shown = ChartPalette::of(app.theme_id());
    paint_config(&mut shown, &config);
    let wide = labels(app, 143.0, 170.0);
    let swatches = Swatches { d, own: &app.colours, p };
    let flag = |key: &str, default: bool| config["candles"][key].as_bool().unwrap_or(default);
    let colour = |key: &str, default: Color| config["candles"][key].as_str().map_or(default, |c| parse_hex_color(c, default));
    let int = |key: &str, default: i64| config[key].as_i64().unwrap_or(default);

    let kind = app.workspace().active().rest.get("priceStyle").and_then(Value::as_str).unwrap_or("candlestick");
    let types = ChartType::ALL.iter().map(|t| (json!(t.id()), chart_type_label(*t).to_string())).collect();
    let kind = Select { key: "priceStyle", options: types, chosen: json!(kind), width: 124.0 };
    let (style, light) = split(app.theme_id());
    let shades = [(false, msg("settings.theme.dark", "Dark")), (true, msg("settings.theme.light", "Light"))];
    let shade = controls::segmented(&shades, light, |light| set("theme", json!(id_of(style, light))), p);
    let card = |s: Style| style_card(s, light, s == style, p);
    let cards = Style::ALL.chunks(2).fold(Column::new().spacing(10), |c, pair| c.push(Row::with_children(pair.iter().map(|s| card(*s))).spacing(10)));
    let mut out = Column::new()
        .push(heading("settings.theme", "Theme", true, p))
        .push(named("seg:theme".into(), shade))
        .push(heading("settings.look", "Style", false, p))
        .push(cards)
        .push(heading("settings.chart_type", "Chart type", false, p))
        .push(line(msg("settings.type", "Type"), wide, select(d, kind, choose("priceStyle"), p), 34.0, p))
        .push(heading("settings.candles", "Candles", false, p));
    let parts = [
        (msg("settings.body", "Body"), "candles.body", flag("body", true), ("candles.up", shown.bull), ("candles.down", shown.bear)),
        (
            msg("settings.borders", "Borders"),
            "candles.borders",
            flag("borders", false),
            ("candles.borderUp", colour("borderUp", shown.bull)),
            ("candles.borderDown", colour("borderDown", shown.bear)),
        ),
        (
            msg("settings.wick", "Wick"),
            "candles.wick",
            flag("wick", true),
            ("candles.wickUp", colour("wickUp", shown.bull)),
            ("candles.wickDown", colour("wickDown", shown.bear)),
        ),
    ];
    for (label, key, on, up, down) in parts {
        let boxed = container(named(format!("chk:{key}"), check(on, label, set(key, json!(!on)), p))).width(wide);
        let pair = row![boxed, swatches.one(up.0, up.1, on), Space::new().width(8), swatches.one(down.0, down.1, on)];
        out = out.push(pair.align_y(Alignment::Center).height(26));
    }
    let spacing = number(d, "candleSpacing", int("candleSpacing", 1), "", p);
    out = out
        .push(line(msg("settings.spacing", "Spacing"), wide, spacing, 34.0, p))
        .push(heading("settings.background", "Background & text", false, p))
        .push(line(msg("settings.bg", "Background"), wide, swatches.one("background", shown.bg, true), 26.0, p))
        .push(line(msg("settings.text_color", "Text color"), wide, swatches.one("textColor", shown.text_muted, true), 26.0, p))
        .push(line(msg("settings.text_size", "Text size"), wide, number(d, "textSize", int("textSize", 11), "", p), 34.0, p))
        .push(line(msg("settings.indicator_text", "Indicator text size"), wide, number(d, "indicatorTextSize", int("indicatorTextSize", 75), "%", p), 34.0, p))
        .push(line(msg("settings.separator", "Panel separator color"), wide, swatches.one("separatorColor", shown.separator, true), 26.0, p))
        .push(line(msg("settings.scale_border", "Scale border color"), wide, swatches.one("scaleBorderColor", shown.border, true), 26.0, p))
        .push(heading("settings.grid", "Grid", false, p));
    let grid = config["grid"].as_bool().unwrap_or(true);
    for (label, key, colour_key) in [
        (msg("settings.vertical", "Vertical"), "gridVertical", "gridColor"),
        (msg("settings.horizontal", "Horizontal"), "gridHorizontal", "gridColor "),
    ] {
        let on = config[key].as_bool().unwrap_or(grid);
        let boxed = container(named(format!("chk:{key}"), check(on, label, set(key, json!(!on)), p))).width(wide);
        // Both rows show the one grid colour; each swatch has its own popover.
        let swatch = if colour_key.ends_with(' ') { swatches.one("gridColor ", shown.grid, true) } else { swatches.one("gridColor", shown.grid, true) };
        out = out.push(row![boxed, swatch].align_y(Alignment::Center).height(26));
    }
    let styles = [("solid", msg("settings.solid", "Solid")), ("dashed", msg("settings.dashed", "Dashed")), ("dotted", msg("settings.dotted", "Dotted"))];
    let styles = styles.into_iter().map(|(v, l)| (json!(v), l.to_string())).collect();
    let style = Select { key: "crosshairStyle", options: styles, chosen: json!(config["crosshairStyle"].as_str().unwrap_or("dashed")), width: 124.0 };
    out = out
        .push(heading("settings.crosshair", "Crosshair", false, p))
        .push(line(msg("settings.color", "Color"), wide, swatches.one("crosshairColor", shown.crosshair, true), 26.0, p))
        .push(line(msg("settings.width", "Width"), wide, number(d, "crosshairWidth", shown.crosshair_width as i64, "", p), 34.0, p))
        .push(line(msg("settings.style", "Style"), wide, select(d, style, choose("crosshairStyle"), p), 34.0, p))
        .push(heading("settings.animation", "Animation", false, p));
    for (key, label, tip) in [
        ("animateZoom", msg("settings.anim.zoom", "Animate zoom"), msg("settings.anim.zoom_tip", "Zoom smoothly rather than in steps.")),
        (
            "panMomentum",
            msg("settings.anim.momentum", "Pan momentum"),
            msg("settings.anim.momentum_tip", "The chart slides on for a moment after you let go, and moves smoothly when you use the keyboard or go to the latest bar."),
        ),
        ("animatePriceScale", msg("settings.anim.scale", "Animate price scale"), msg("settings.anim.scale_tip", "The price scale changes smoothly while you zoom or move the chart.")),
        ("animatePrice", msg("settings.anim.price", "Animate price changes"), msg("settings.anim.price_tip", "The latest bar moves smoothly to a new price.")),
        ("revealOnLoad", msg("settings.anim.reveal", "Reveal on load"), msg("settings.anim.reveal_tip", "The candles appear one after another when a chart opens. You see it from the next chart you open.")),
    ] {
        let on = animated(&config, key);
        let info = container(text("i").size(10).color(p.text_muted))
            .center_x(16)
            .center_y(16)
            .style(move |_| container::Style {
                background: Some(with_alpha(p.bright, 0.06).into()),
                border: iced::Border { radius: 8.0.into(), ..Default::default() },
                ..Default::default()
            });
        let info = controls::tip(info, tip, iced::widget::tooltip::Position::Top, p);
        let boxed = named(format!("chk:{key}"), check(on, label, set(key, json!(!on)), p));
        out = out.push(row![boxed, info].spacing(8).align_y(Alignment::Center).height(22));
    }
    out
}

fn advanced<'a>(d: &'a Prefs, app: &'a App, p: ChartPalette) -> Column<'a, Message> {
    let wide = labels(app, 120.7, 170.0);
    let config = app.chart_config();
    let int = |key: &str, default: i64| config[key].as_i64().unwrap_or(default);
    let zones = zentra_workspace::time::ZONES
        .iter()
        .map(|z| (json!(z.0), if z.0 == "Etc/UTC" { "UTC".to_string() } else { z.0.to_string() }))
        .collect();
    let zone = Select { key: "timezone", options: zones, chosen: json!(app.zone()), width: 124.0 };
    let languages = LANGUAGES.iter().map(|l| (json!(l.0), l.1.to_string())).collect();
    let language = Select { key: "language", options: languages, chosen: json!(app.language()), width: 124.0 };
    let bars = BARS.iter().map(|n| (json!(n), n.to_string())).collect();
    let bars = Select { key: "barsToFetch", options: bars, chosen: json!(app.chosen_bars().unwrap_or(1000)), width: 124.0 };
    let modes = vec![(json!("wheel"), msg("settings.fav.wheel", "Alt wheel").to_string()), (json!("bar"), msg("settings.fav.bar", "Floating bar").to_string())];
    let mode = Select { key: "favoritesMode", options: modes, chosen: json!(if app.favorites_bar() { "bar" } else { "wheel" }), width: 124.0 };
    let o = &app.engine.options;
    let view = &app.view_state;
    let mode_now = match o.price_scale_mode {
        PriceScaleMode::Linear => "linear",
        PriceScaleMode::Percentage => "percentage",
        PriceScaleMode::Indexed => "indexed",
        PriceScaleMode::Logarithmic => "logarithmic",
    };
    let scales = vec![
        (json!("linear"), msg("axis.regular", "Regular").to_string()),
        (json!("percentage"), msg("axis.percent", "Percent").to_string()),
        (json!("indexed"), msg("axis.indexed", "Indexed to 100").to_string()),
        (json!("logarithmic"), msg("axis.log", "Logarithmic").to_string()),
    ];
    let scale = Select { key: "priceScale", options: scales, chosen: json!(mode_now), width: 124.0 };
    // `key` holds `on` when the box is checked.
    let flag = |key: &'static str, label: &'static str, on: bool| -> Element<'a, Message> {
        let next = if key == "includeOverlaysInAutoScale" { on } else { !on };
        container(named(format!("chk:{key}"), check(on, label, set(key, json!(next)), p))).center_y(22).into()
    };
    let breaks = config["sessionBreaks"].as_bool().unwrap_or(false);
    let watermark = app.workspace().active().rest.get("watermark").and_then(Value::as_bool).unwrap_or(false);
    Column::new()
        .push(heading("settings.price_scale", "Price scale", true, p))
        .push(line(msg("settings.mode", "Mode"), wide, select(d, scale, choose("priceScale"), p), 34.0, p))
        .push(flag("invertScale", msg("axis.invert", "Invert scale"), o.price_scale_inverted))
        .push(flag("includeOverlaysInAutoScale", msg("axis.price_only", "Scale price chart only"), !o.include_overlays_in_autoscale))
        .push(flag("axisLabels", msg("settings.axis_labels", "Axis labels"), o.axis_labels))
        .push(heading("settings.price_lines", "Price lines", false, p))
        .push(flag("showLastPriceLine", msg("axis.last_price", "Last price line"), o.show_last_price_line))
        .push(flag("lastPriceLabel", msg("settings.last_price_label", "Last price label"), o.last_price_label))
        .push(flag("countdown", msg("settings.countdown", "Countdown to bar close"), o.countdown))
        .push(flag("bidAskLines", msg("settings.bid_ask", "Bid and ask lines"), config["bidAskLines"] == true))
        .push(heading("settings.status_line", "Status line", false, p))
        .push(flag("statusline.market", msg("settings.market", "Market status"), view.status.market))
        .push(flag("statusline.ohlc", msg("settings.ohlc", "OHLC values"), view.status.prices))
        .push(flag("statusline.change", msg("settings.change", "Bar change values"), view.status.change))
        .push(heading("settings.indicators", "Indicators", false, p))
        .push(flag("indicatorTitles", msg("settings.titles", "Titles"), view.legend.0))
        .push(flag("indicatorValues", msg("settings.values", "Values"), view.legend.1))
        .push(heading("settings.time_zone", "Time zone", false, p))
        .push(line(msg("settings.time_zone", "Time zone"), wide, select(d, zone, choose("timezone"), p), 34.0, p))
        .push(heading("settings.margins", "Margins", false, p))
        .push(line(msg("settings.top", "Top"), wide, number(d, "marginTop", int("marginTop", DEFAULT_MARGIN), "%", p), 34.0, p))
        .push(line(msg("settings.bottom", "Bottom"), wide, number(d, "marginBottom", int("marginBottom", DEFAULT_MARGIN), "%", p), 34.0, p))
        .push(line(msg("settings.right", "Right"), wide, number(d, "rightOffset", int("rightOffset", 10), msg("settings.bars", "bars"), p), 34.0, p))
        .push(heading("settings.data", "Data", false, p))
        .push(line(msg("settings.bars_to_fetch", "Bars to fetch"), wide, select(d, bars, choose("barsToFetch"), p), 34.0, p))
        .push(heading("settings.favorites", "Favorite drawing tools", false, p))
        .push(line(msg("settings.show_favorites", "Show favorites as"), wide, select(d, mode, choose("favoritesMode"), p), 34.0, p))
        .push(heading("settings.chart", "Chart", false, p))
        .push(named("chk:sessionBreaks".into(), check(breaks, msg("settings.session_breaks", "Session breaks"), set("sessionBreaks", json!(!breaks)), p)))
        .push(named("chk:watermark".into(), check(watermark, msg("settings.watermark", "Watermark"), set("watermark", json!(!watermark)), p)))
        .push(heading("settings.language", "Language", false, p))
        .push(line(msg("settings.language", "Language"), wide, select(d, language, choose("language"), p), 34.0, p))
        .push(heading("settings.old_app", "The old Zentra", false, p))
        .push(named(
            "btn:import".into(),
            controls::outline_button(
                msg("settings.import", "Import from the old Zentra"),
                app.can_import().then(|| Message::Import(ImportMsg::Ask)),
                p,
            ),
        ))
        .push(heading("settings.agents", "Agents", false, p))
        .push(named("chk:agents".into(), check(app.agent.enabled, msg("settings.agents.allow", "Allow agents"), Message::Agent(AgentMsg::Allow(!app.agent.enabled)), p)))
}

fn trading<'a>(d: &'a Prefs, app: &'a App, p: ChartPalette) -> Column<'a, Message> {
    let t = &app.trading.display;
    let wide = labels(app, 174.2, 200.0);
    let toggle = |label: &'static str, on: bool, key: DisplayKey, height: f32| {
        container(named(format!("chk:{key:?}"), check(on, label, display(key, json!(!on)), p))).center_y(height)
    };
    let sounds = |key: &'static str, chosen: &str| {
        let options = SOUNDS.iter().map(|s| (json!(s.0), s.1.to_string())).collect();
        Select { key, options, chosen: json!(chosen), width: 124.0 }
    };
    let values = Select {
        key: "lineValues",
        options: vec![
            (json!("money"), msg("settings.values.money", "Profit and loss").to_string()),
            (json!("r"), msg("settings.values.r", "R multiple").to_string()),
            (json!("percent"), msg("settings.values.percent", "Percent").to_string()),
        ],
        chosen: json!(match t.line_values {
            LineValues::Money => "money",
            LineValues::R => "r",
            LineValues::Percent => "percent",
        }),
        width: 124.0,
    };
    let days = CLOSED_TRADE_DAYS
        .iter()
        .map(|n| (json!(n), format!("{} {n} {}", msg("settings.last", "Last"), msg("settings.days", "days"))))
        .chain([(json!(0), msg("settings.off", "Off").to_string())])
        .collect();
    let closed = Select { key: "closedDays", options: days, chosen: json!(if t.closed_trades { t.closed_trades_days } else { 0 }), width: 124.0 };
    let volume = controls::slider_bar(0.0..=100.0, t.volume as f32, |v| Message::Trade(crate::state::trade_app::TradeMsg::Display(DisplayKey::Volume, json!(v))), p)
        .on_release(Message::Trade(crate::state::trade_app::TradeMsg::HearVolume));
    let sound = row![
        container(toggle(msg("settings.sound", "Execution sound"), t.sound, DisplayKey::Sound, 20.0)).width(wide),
        named("speaker".into(), glyph(&glyphs::SPEAKER, 16.0, p.text_muted)),
        Space::new().width(15),
        named("volume".into(), container(volume).width(146)),
    ]
    .align_y(Alignment::Center)
    .height(20);
    let token = controls::field(&controls::fit("12345678:AA…", 14.0, 82.0), &t.telegram_token, |v| Message::Trade(crate::state::trade_app::TradeMsg::TelegramToken(v)), p)
        .on_submit(Message::Trade(crate::state::trade_app::TradeMsg::TelegramConnect))
        .secure(true)
        .line_height(Pixels(18.0))
        .width(100);
    let mut out = Column::new()
        .push(toggle(msg("settings.order_bar", "Order bar"), t.one_click, DisplayKey::OrderBar, 20.0))
        .push(line(msg("settings.line_values", "Values on trade lines"), wide, select(d, values, |v| display(DisplayKey::LineValues, v), p), 34.0, p))
        .push(sound)
        .push(line(msg("settings.entry_filled", "Entry filled"), wide, select(d, sounds("entrySound", &t.entry_sound), |v| display(DisplayKey::EntrySound, v), p), 34.0, p))
        .push(line(msg("settings.tp_hit", "Take profit hit"), wide, select(d, sounds("tpSound", &t.tp_sound), |v| display(DisplayKey::TpSound, v), p), 34.0, p))
        .push(line(msg("settings.sl_hit", "Stop loss hit"), wide, select(d, sounds("slSound", &t.sl_sound), |v| display(DisplayKey::SlSound, v), p), 34.0, p))
        .push(toggle(msg("settings.notify", "System notifications"), t.notify, DisplayKey::Notify, 22.0))
        .push(toggle(msg("settings.telegram", "Telegram notifications"), t.telegram, DisplayKey::Telegram, 22.0))
        .push(line(msg("settings.telegram_token", "Telegram bot token"), wide, named("num:token".into(), token), 34.0, p));
    // Without a chat nothing is sent; asked for only once Telegram is on.
    if t.telegram {
        let chat = controls::field("", &t.telegram_chat, |v| Message::Trade(crate::state::trade_app::TradeMsg::Display(DisplayKey::TelegramChat, json!(v))), p)
            .line_height(Pixels(18.0))
            .width(124);
        out = out.push(line(msg("settings.telegram_chat", "Telegram chat"), wide, chat, 34.0, p));
    }
    out.push(line(
        msg("settings.closed_trades", "Closed trades on the chart"),
        wide,
        select(d, closed, |v| pref(PrefMsg::Closed(v.as_u64().unwrap_or(0))), p),
        34.0,
        p,
    ))
}

fn category(name: &str) -> (&'static str, &'static str) {
    match name {
        "Chart" => ("settings.cat.chart", "Chart"),
        "Drawings" => ("settings.cat.drawings", "Drawings"),
        "Edit" => ("settings.cat.edit", "Edit"),
        "Indicators" => ("settings.cat.indicators", "Indicators"),
        "Help" => ("settings.cat.help", "Help"),
        "Tabs" => ("settings.cat.tabs", "Tabs"),
        "Trading" => ("settings.cat.trading", "Trading"),
        _ => ("settings.cat.replay", "Replay"),
    }
}

fn shortcuts<'a>(d: &'a Prefs, app: &'a App, p: ChartPalette) -> Column<'a, Message> {
    let wide = labels(app, 235.9, 250.0);
    let mut out = Column::new();
    let mut last = "";
    for c in &COMMANDS {
        if c.category != last {
            let (id, english) = category(c.category);
            out = out.push(heading(id, english, last.is_empty(), p));
            last = c.category;
        }
        let keys = if d.capture == Some(c.id) {
            msg("settings.press_keys", "Press keys or a mouse side button…").to_string()
        } else {
            app.shortcuts.keys(c.id).iter().map(|k| pretty(k)).collect::<Vec<_>>().join(", ")
        };
        let small = |label: String, width: f32, message| {
            button(container(text(label).size(12).wrapping(text::Wrapping::None)).center(Length::Fill))
                .width(width)
                .height(30)
                .padding(0)
                .style(controls::face(p, Some(p.bg), p.text, p.border, 6.0))
                .on_press(message)
        };
        let key_width = (controls::text_width(&keys, 12.0) + 22.0).max(120.0);
        let reset = msg("settings.shortcut.reset", "Reset");
        let reset_width = controls::text_width(reset, 12.0) + 29.0;
        out = out.push(
            row![
                words(command_label(c.id, c.label), with_alpha(p.text, 0.85)).width(wide),
                named(format!("key:{}", c.id), small(keys, key_width, pref(PrefMsg::Capture(c.id)))),
                Space::new().width(8),
                named(format!("reset:{}", c.id), small(reset.to_string(), reset_width, pref(PrefMsg::ResetKey(c.id)))),
            ]
            .align_y(Alignment::Center)
            .height(30),
        );
    }
    out
}

/// `ctrl+shift+t` as `Ctrl+Shift+T`, a side button of the mouse as `Mouse 4`.
pub fn pretty(chord: &str) -> String {
    chord
        .split('+')
        .map(|part| {
            if let Some(n) = part.strip_prefix("mouse") {
                return format!("Mouse {n}");
            }
            let mut c = part.chars();
            c.next().map_or_else(String::new, |f| f.to_uppercase().chain(c).collect())
        })
        .collect::<Vec<_>>()
        .join("+")
}
