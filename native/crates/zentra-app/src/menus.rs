//! Every menu: the chart bar's, the context menus, the price axis, the tabs and the flyouts.

use iced::widget::{Column, Row, Space, column, container, mouse_area, opaque, row, text};
use iced::{Alignment, Color, Element, Length, Point};
use zentra_chart::{ChartPalette, with_alpha};
use zentra_core::{ChartType, PriceScaleMode, format_timeframe_label};
use zentra_drawings::{Group, TOOLS};
use zentra_workspace::grid::LayoutId;
use zentra_workspace::workspace::SyncLink;

use crate::icons::button::button;
use crate::icons::controls::{self, Entry, Item, Look};
use crate::i18n::msg;
use crate::icons::glyphs::{self, Shape, glyph};
use crate::icons::tool_icon;
use crate::state::chart_acts::{ChartAct, PaneAct};
use crate::state::dialogs::DialogMsg;
use crate::state::legend_app::LegendMsg;
use crate::state::drawing_app::{DrawingMsg, rail_key};
use crate::state::wheel_app::tool_label;
use crate::state::{App, ChartTypeOption, Menu, Message, RightPanel, Sub};

fn item<'a>(shape: &'static Shape, label: impl Into<String>, message: Option<Message>, p: ChartPalette) -> Entry<'a, Message> {
    Entry::Item(Item { icon: Some(glyph(shape, 16.0, p.text_muted)), ..Item::new(label, message) })
}

/// A choice with a tick while it is on.
fn mark<'a>(label: &'static str, on: bool, message: Message, p: ChartPalette) -> Entry<'a, Message> {
    let icon: Element<'a, Message> = if on { glyph(&glyphs::CHECK, 12.0, p.bright) } else { Space::new().into() };
    Entry::Item(Item { icon: Some(icon), ..Item::new(label, Some(message)) })
}

fn plain<'a>(label: impl Into<String>, message: Option<Message>) -> Entry<'a, Message> {
    Entry::Item(Item::new(label, message))
}

fn chart_shape(t: ChartType) -> &'static Shape {
    match t {
        ChartType::Bar => &glyphs::BARS,
        ChartType::Line | ChartType::StepLine => &glyphs::LINE_CHART,
        ChartType::Area => &glyphs::AREA,
        ChartType::Baseline => &glyphs::BASELINE,
        _ => &glyphs::CANDLES,
    }
}

/// The intervals today's app lists, in its groups.
const INTERVALS: [&[&str]; 4] = [
    &["15S", "30S"],
    &["1", "2", "3", "4", "5", "6", "10", "12", "15", "20", "30", "45"],
    &["60", "120", "180", "240", "360", "480", "720"],
    &["D", "W", "M"],
];

fn interval_label(id: &str) -> String {
    match id {
        "M" => "1M".into(),
        _ => format_timeframe_label(id),
    }
}

fn timeframe<'a>(app: &'a App, p: ChartPalette) -> Vec<Entry<'a, Message>> {
    let starred = app.favorite_timeframes();
    let mut list = Vec::new();
    for (i, group) in INTERVALS.iter().enumerate() {
        if i > 0 {
            list.push(Entry::Separator);
        }
        for id in *group {
            let message = Some(Message::SelectTimeframe((*id).into()));
            let on = starred.iter().any(|t| t == id);
            let (shape, ink) = if on { (&glyphs::STAR_FILLED, controls::GOLD) } else { (&glyphs::STAR, with_alpha(p.text_muted, 0.45)) };
            let star = controls::icon_button(shape, 22.0, 12.0, ink, false, Some(Message::FavoriteTimeframe((*id).into())), p);
            list.push(Entry::Item(Item { checked: app.engine.timeframe == *id, tail: Some(star), ..Item::new(interval_label(id), message) }));
        }
    }
    list
}

/// A layout as the menu names it: the ones with a big chart by their words, a grid by its id.
fn layout_name(layout: LayoutId) -> String {
    match layout {
        LayoutId::ThreeL => msg("layout.big_left_2", "Big left, 2 right").into(),
        LayoutId::FourL => msg("layout.big_left_3", "Big left, 3 right").into(),
        LayoutId::ThreeR => msg("layout.big_right_2", "2 left, big right").into(),
        LayoutId::ThreeT => msg("layout.big_top_2", "Big top, 2 bottom").into(),
        LayoutId::FourT => msg("layout.big_top_3", "Big top, 3 bottom").into(),
        LayoutId::ThreeB => msg("layout.big_bottom_2", "2 top, big bottom").into(),
        even => even.id(),
    }
}

fn more<'a>(app: &'a App, p: ChartPalette) -> Vec<Entry<'a, Message>> {
    let cell: &crate::state::Cell = app;
    let layout = app.doc.tab(&app.tab_id()).map_or(LayoutId::One, |t| t.workspace.layout());
    let sub = |shape, label: String, which: Sub| {
        Entry::Item(Item {
            icon: Some(glyph(shape, 16.0, p.text_muted)),
            open: app.submenu == Some(which),
            ..Item::new(label, Some(Message::Submenu(which)))
        })
    };
    let drawn = !cell.view_state.drawings.manager.all().is_empty();
    let drawing = |m: DrawingMsg| Message::Drawing(m);
    let mut list = vec![
        sub(&glyphs::CANDLES, format!("{} — {}", msg("menu.chart_style", "Chart style"), ChartTypeOption(cell.engine.chart_type)), Sub::Style),
        Entry::Item(Item {
            icon: Some(super::layout_view::icon(layout, 16.0, p.text_muted)),
            open: app.submenu == Some(Sub::Layout),
            ..Item::new(format!("{} — {}", msg("menu.layout", "Layout"), layout_name(layout)), Some(Message::Submenu(Sub::Layout)))
        }),
        sub(&glyphs::PRESETS, msg("menu.presets", "Presets").into(), Sub::Presets),
        sub(&glyphs::BELL, msg("menu.alerts", "Alerts").into(), Sub::Alerts),
        item(&glyphs::CAMERA, msg("menu.screenshot", "Download screenshot"), Some(Message::Screenshot), p),
        sub(&glyphs::TEMPLATE, msg("menu.templates", "Indicator templates").into(), Sub::Templates),
        Entry::Separator,
        item(&glyphs::TREE, msg("objects.title.menu", "Object tree"), Some(Message::ToggleRightPanel(RightPanel::Objects)), p),
        item(&glyphs::TABLE, msg("menu.data_window", "Data window"), Some(Message::ToggleRightPanel(RightPanel::DataWindow)), p),
        Entry::Separator,
        item(&glyphs::UNDO, msg("toolbar.undo", "Undo"), (!cell.undo.is_empty()).then(|| drawing(DrawingMsg::Undo)), p),
        item(&glyphs::REDO, msg("toolbar.redo", "Redo"), (!cell.redo.is_empty()).then(|| drawing(DrawingMsg::Redo)), p),
        // What today's app has nowhere.
        Entry::Separator,
        item(&glyphs::LOCK, msg("drawing.lock_all", "Lock all"), drawn.then(|| drawing(DrawingMsg::LockAll)), p),
        item(&glyphs::EYE_OFF, msg("drawing.hide_all", "Hide all"), drawn.then(|| drawing(DrawingMsg::HideAll)), p),
        item(&glyphs::POPOUT, msg("tabs.reopen", "Reopen closed"), app.doc.can_reopen().then_some(Message::ReopenTab), p),
    ];
    if app.uses_mt5() {
        list.push(Entry::Note(format!("MT5 127.0.0.1:{}", zentra_backend::mt5_bridge::DEFAULT_TERMINAL_PORT)));
    } else if app.platform.trades() {
        list.push(Entry::Note(msg("footer.offline_short", "Demo, no terminal").to_string()));
    }
    list
}

/// The layouts with one big chart, as the popover lines them up.
const SPECIAL: [[LayoutId; 3]; 2] = [[LayoutId::ThreeL, LayoutId::FourL, LayoutId::ThreeR], [LayoutId::ThreeT, LayoutId::FourT, LayoutId::ThreeB]];

fn layout_popover<'a>(app: &'a App, p: ChartPalette) -> Element<'a, Message> {
    let tab = app.doc.tab(&app.tab_id());
    let now = tab.map(|t| t.workspace.layout());
    let mut specials = Column::new().spacing(4);
    for line in SPECIAL {
        specials = specials.push(line.into_iter().fold(Row::new().spacing(4), |r, l| {
            let on = now == Some(l);
            let ink = if on { p.bright } else { p.text_muted };
            let tile = button(container(super::layout_view::icon(l, 24.0, ink)).center(Length::Fill))
                .width(41.3)
                .height(32)
                .padding(0)
                .style(controls::face(p, on.then_some(with_alpha(p.bright, 0.16)), ink, Color::TRANSPARENT, 4.0))
                .on_press(Message::SetLayout(l));
            r.push(controls::tip(tile, layout_name(l), iced::widget::tooltip::Position::Bottom, p))
        }));
    }
    let heading = |s: &str| controls::caption(s, 10.0, controls::semibold(), with_alpha(p.text_muted, p.text_muted.a * 0.35), 1.2);
    let hint = container(text("?").size(9).font(controls::semibold()).color(p.text_muted))
        .center(14)
        .style(move |_| container::Style { border: iced::Border { color: p.strong, width: 1.0, radius: 7.0.into() }, ..Default::default() });
    let hint = controls::tip(hint, msg("layout.grid_hint", "Pick how many columns and rows of charts you want."), iced::widget::tooltip::Position::Bottom, p);
    let title = row![heading(msg("menu.layout", "Layout")), hint].spacing(8).align_y(Alignment::Center);
    let left = column![
        container(title).height(24).align_y(Alignment::Start),
        container(super::layout_view::picker(now, p)).center_x(Length::Fill),
        container(specials).padding(iced::padding::top(8))
    ]
    .width(132);
    let links = [
        (SyncLink::Symbol, msg("links.symbol", "Symbol")),
        (SyncLink::Timeframe, msg("links.interval", "Interval")),
        (SyncLink::Crosshair, msg("links.crosshair", "Crosshair")),
    ];
    let mut sync = column![container(heading(msg("menu.sync", "Sync"))).height(20)].spacing(4).width(122);
    for (link, label) in links {
        let on = tab.is_some_and(|t| t.workspace.sync.get(link));
        sync = sync.push(
            row![text(label).size(13).width(Length::Fill), controls::switch(on, Some(Message::ToggleSync(link)), p)]
                .height(30)
                .align_y(Alignment::Center)
                .padding([0, 8]),
        );
    }
    opaque(container(row![left, container(Space::new()).width(1).height(211).style(move |_| p.border.into()), sync].spacing(14)).padding([10, 12]).style(controls::popup(p, p.strong, 6.0)))
}

fn submenu<'a>(app: &'a App, sub: Sub, p: ChartPalette) -> Element<'a, Message> {
    let cell: &crate::state::Cell = app;
    match sub {
        Sub::Labels | Sub::Levels => controls::menu(axis_sub(app, sub), Look::Values, 200.0, 200.0, p),
        Sub::Style => {
            let style = |t: ChartType, label: String| {
                let on = cell.engine.chart_type == t;
                Entry::Item(Item {
                    icon: Some(glyph(chart_shape(t), 16.0, if on { p.bg } else { p.text_muted })),
                    checked: on,
                    ..Item::new(label, Some(Message::SelectChartType(ChartTypeOption(t))))
                })
            };
            let named = |t: ChartType| style(t, ChartTypeOption(t).to_string());
            let list = vec![
                named(ChartType::Candlestick),
                named(ChartType::Bar),
                named(ChartType::Line),
                named(ChartType::Area),
                named(ChartType::Baseline),
                named(ChartType::HeikinAshi),
                Entry::Separator,
                named(ChartType::HollowCandle),
                named(ChartType::Columns),
                named(ChartType::StepLine),
                named(ChartType::Renko),
            ];
            controls::menu(list, Look::Boxed, 180.0, 600.0, p)
        }
        Sub::Layout => layout_popover(app, p),
        Sub::Presets => {
            let library = app.library();
            let mut list = vec![plain(msg("menu.save_preset", "Save preset as…"), Some(Message::Dialog(DialogMsg::OpenLayouts))), Entry::Separator];
            if library.presets.is_empty() {
                list.push(Entry::Note(msg("menu.no_presets", "No saved presets").into()));
            }
            for preset in &library.presets {
                list.push(plain(preset.name.clone(), Some(Message::LoadPreset(preset.name.clone()))));
            }
            controls::menu(list, Look::Values, 220.0, 500.0, p)
        }
        Sub::Alerts => {
            let mut list = Vec::new();
            for (i, alert) in app.trading.alerts.0.iter().enumerate() {
                let label = format!("{} {}  ×", alert.symbol, alert.price);
                list.push(plain(label, Some(Message::Trade(crate::state::trade_app::TradeMsg::RemoveAlert(i)))));
            }
            if list.is_empty() {
                list.push(Entry::Note(msg("menu.no_alerts", "No alerts yet").into()));
            }
            controls::menu(list, Look::Values, 180.0, 500.0, p)
        }
        Sub::Templates => {
            let mut list = vec![plain(msg("menu.save_template", "Save indicator template…"), Some(Message::NameTemplate)), Entry::Separator];
            let saved = app.templates();
            if saved.is_empty() {
                list.push(Entry::Note(msg("menu.no_templates", "No saved templates").into()));
            }
            for name in saved {
                list.push(plain(name.clone(), Some(Message::ApplyTemplate(name))));
            }
            controls::menu(list, Look::Values, 220.0, 500.0, p)
        }
    }
}

/// The menu of the chart and of a drawing.
fn context<'a>(app: &'a App, price: Option<f64>, p: ChartPalette) -> Vec<Entry<'a, Message>> {
    let cell: &crate::state::Cell = app;
    let boxed = |shape, label: &'static str, message: Option<Message>| {
        Entry::Item(Item { icon: Some(glyph(shape, 16.0, p.text_muted)), ..Item::new(label, message) })
    };
    let drawn = !cell.view_state.drawings.manager.all().is_empty();
    let indicated = cell.view_state.volume || !cell.shown_indicators().is_empty();
    let mut out = Vec::new();
    if let Some(price) = price {
        let add = Message::Trade(crate::state::trade_app::TradeMsg::AddAlert(price));
        out.push(boxed(&glyphs::BELL, msg("context.alert", "Add alert at this price"), Some(add)));
        out.push(Entry::Separator);
    }
    out.extend([
        boxed(&glyphs::RESET, msg("context.reset", "Reset chart view"), Some(Message::FitView)),
        Entry::Separator,
        boxed(&glyphs::ERASER, msg("context.remove_drawings", "Remove drawings"), drawn.then_some(Message::Drawing(DrawingMsg::RemoveAll))),
        boxed(&glyphs::INDICATORS, msg("context.remove_indicators", "Remove indicators"), indicated.then_some(Message::RemoveIndicators)),
        Entry::Separator,
        boxed(&glyphs::POPOUT, msg("context.pop", "Pop out into a new window"), Some(Message::PopChart)),
        Entry::Separator,
        boxed(&glyphs::SETTINGS, msg("context.settings", "Settings…"), Some(Message::Dialog(DialogMsg::OpenChart))),
    ]);
    out
}

fn axis<'a>(app: &'a App, pane: &str) -> Vec<Entry<'a, Message>> {
    let cell: &crate::state::Cell = app;
    let auto = cell.engine.price_scales.get(pane).is_none_or(|s| s.auto_scale);
    let inverted = cell.engine.price_scales.get(pane).is_some_and(|s| s.inverted);
    let mode = cell.engine.options.price_scale_mode;
    let p = cell.view_state.ui;
    // A check mark left of the chosen entries, the same room left of the others.
    let mark = |label: &'static str, on: bool, message: Message| mark(label, on, message, p);
    let parent = |label: &'static str, which: Sub| {
        Entry::Item(Item { icon: Some(Space::new().into()), submenu: true, open: app.submenu == Some(which), ..Item::new(label, Some(Message::Submenu(which))) })
    };
    if pane != "main" {
        // The scale modes and labels are the price chart's.
        let act = |a: PaneAct| Message::OnChart(app.active.clone(), ChartAct::Pane(pane.to_string(), a));
        return vec![
            mark(msg("axis.auto", "Auto (fit the visible bars)"), auto, act(PaneAct::Auto)),
            mark(msg("axis.invert", "Invert scale"), inverted, act(PaneAct::Invert)),
            Entry::Separator,
            Entry::Item(Item { icon: Some(Space::new().into()), ..Item::new(msg("axis.more", "More settings…"), Some(Message::Dialog(DialogMsg::OpenChart))) }),
        ];
    }
    let scale = |label: &'static str, m: PriceScaleMode| mark(label, mode == m, Message::SelectScaleMode(m));
    vec![
        mark(msg("axis.auto", "Auto (fit the visible bars)"), auto, Message::ToggleAutoScale),
        mark(msg("axis.price_only", "Scale price chart only"), !cell.engine.options.include_overlays_in_autoscale, Message::ToggleChartSetting("includeOverlaysInAutoScale")),
        mark(msg("axis.invert", "Invert scale"), inverted, Message::ToggleInvertScale),
        Entry::Separator,
        scale(msg("axis.regular", "Regular"), PriceScaleMode::Linear),
        scale(msg("axis.percent", "Percent"), PriceScaleMode::Percentage),
        scale(msg("axis.indexed", "Indexed to 100"), PriceScaleMode::Indexed),
        scale(msg("axis.log", "Logarithmic"), PriceScaleMode::Logarithmic),
        Entry::Separator,
        parent(msg("axis.labels", "Labels"), Sub::Labels),
        parent(msg("axis.levels", "Levels"), Sub::Levels),
        Entry::Separator,
        Entry::Item(Item { icon: Some(Space::new().into()), ..Item::new(msg("axis.more", "More settings…"), Some(Message::Dialog(DialogMsg::OpenChart))) }),
    ]
}

/// What the price axis menu's "Labels" and "Levels" switch.
fn axis_sub<'a>(app: &'a App, which: Sub) -> Vec<Entry<'a, Message>> {
    let cell: &crate::state::Cell = app;
    let p = cell.view_state.ui;
    let mark = |label: &'static str, on: bool, key: &'static str| {
        let icon: Element<'a, Message> = if on { glyph(&glyphs::CHECK, 12.0, p.bright) } else { Space::new().into() };
        Entry::Item(Item { icon: Some(icon), ..Item::new(label, Some(Message::ToggleChartSetting(key))) })
    };
    let o = &cell.engine.options;
    if which == Sub::Labels {
        vec![
            mark(msg("axis.axis_labels", "Price axis labels"), o.axis_labels, "axisLabels"),
            mark(msg("settings.last_price_label", "Last price label"), o.last_price_label, "lastPriceLabel"),
            mark(msg("settings.countdown", "Countdown to bar close"), o.countdown, "countdown"),
        ]
    } else {
        vec![mark(msg("axis.last_price", "Last price line"), o.show_last_price_line, "showLastPriceLine")]
    }
}

fn tab<'a>(app: &'a App, window: &str, id: &str) -> Vec<Entry<'a, Message>> {
    let id = id.to_string();
    let close = plain(msg("tabs.close", "Close"), app.doc.closable(&id).then(|| Message::CloseTab(id.clone())));
    if app.doc.tab(&id).is_some_and(|t| t.home) {
        return vec![close];
    }
    let main = app.doc.windows.first().is_some_and(|w| w.id == window);
    let moved = if main {
        let chart = app.doc.closable(&id) && app.tool_of(&id).is_none();
        plain(msg("tabs.to_window", "Move to new window"), chart.then(|| Message::TabToWindow(id.clone())))
    } else {
        plain(msg("tabs.to_main", "Move to main window"), Some(Message::TabToMain(id.clone())))
    };
    vec![
        plain(msg("tabs.rename", "Rename"), Some(Message::StartRename(id.clone()))),
        plain(msg("tabs.left", "Move left"), Some(Message::MoveTab(id.clone(), -1))),
        plain(msg("tabs.right", "Move right"), Some(Message::MoveTab(id.clone(), 1))),
        moved,
        close,
    ]
}

fn section_name(group: Group) -> &'static str {
    match group {
        Group::Lines => msg("drawing.group.lines", "Lines"),
        Group::Channels => msg("drawing.group.channels_only", "Channels"),
        Group::Pitchforks => msg("drawing.group.pitchforks", "Pitchforks"),
        Group::Fibonacci => msg("drawing.group.fibonacci", "Fibonacci"),
        Group::PriceAction => msg("drawing.group.price_action", "Price action"),
        Group::Gann => msg("drawing.group.gann", "Gann"),
        Group::Geometry => msg("drawing.group.geometry", "Geometry"),
        Group::Patterns => msg("drawing.group.patterns", "Patterns"),
        Group::Elliott => msg("drawing.group.elliott", "Elliott waves"),
        Group::Harmonics => msg("drawing.group.harmonics", "Harmonics"),
        Group::Brushes => msg("drawing.group.brushes", "Brushes"),
        Group::Arrows => msg("drawing.group.arrows", "Arrows"),
        Group::Shapes => msg("drawing.group.shapes", "Shapes"),
        Group::Annotations => msg("drawing.group.text", "Text"),
        Group::Trading => msg("drawing.group.measurements", "Measurements"),
        Group::Volume => msg("drawing.group.volume", "Volume"),
        Group::Icons => msg("drawing.group.icons", "Icons"),
    }
}

/// The tools of one rail button, under their section names. A right press stars a tool for the
/// quick wheel.
/// The list and the height it takes.
pub fn flyout<'a>(app: &'a App, open: Group, most: f32, p: ChartPalette) -> (Element<'a, Message>, f32) {
    let manager = &app.view_state.drawings.manager;
    let starred = |id: &str| manager.settings.favourites.iter().any(|s| s == id);
    let mut list = Vec::new();
    let mut section = None;
    // Today's flyouts do not list the two one-way ranges; "Date & Price Range" measures both.
    for t in TOOLS.iter().filter(|t| rail_key(t) == open && !matches!(t.id, "price-range" | "date-range")) {
        if section != Some(t.group) {
            if section.is_some() {
                list.push(Entry::Separator);
            }
            list.push(Entry::Section(section_name(t.group)));
            section = Some(t.group);
        }
        let command = match t.id {
            "trendline" => "desktop.drawing.trendline",
            "hline" => "desktop.drawing.hline",
            "vline" => "desktop.drawing.vline",
            _ => "",
        };
        let shortcut = app.shortcuts.keys(command).first().map(|k| crate::ui::prefs_view::pretty(k)).unwrap_or_default();
        list.push(Entry::Item(Item {
            icon: Some(tool_icon(t.id, 24.0, if manager.tool() == Some(t.id) { p.surface } else { p.text })),
            checked: manager.tool() == Some(t.id),
            shortcut,
            star: Some((starred(t.id), Message::Drawing(DrawingMsg::Star(t.id)))),
            ..Item::new(tool_label(t), Some(Message::Drawing(DrawingMsg::Tool(t.id))))
        }));
    }
    let height = controls::menu_height(&list, Look::Tools).min(most);
    // Each of today's lists is as wide as its own words; longer translations widen it.
    let usual: f32 = match open {
        Group::Lines => 271.3,
        Group::Fibonacci => 285.0,
        Group::Patterns => 298.0,
        Group::Trading => 287.0,
        Group::Shapes => 230.0,
        Group::Annotations => 186.0,
        _ => 157.0,
    };
    let longest = TOOLS.iter().filter(|t| rail_key(t) == open).map(|t| controls::text_width(tool_label(t), 13.0)).fold(0.0, f32::max);
    (controls::menu(list, Look::Tools, usual.max(longest + 90.0).ceil(), most, p), height)
}

/// The strengths of the magnet.
pub fn magnet_list<'a>(app: &'a App, p: ChartPalette) -> Element<'a, Message> {
    use zentra_drawings::Magnet;
    let now = app.view_state.drawings.manager.settings.magnet;
    let name = container(controls::caption(msg("drawing.toolbar.magnet", "Magnet"), 11.0, controls::semibold(), p.text_muted, 0.44)).height(22).padding(iced::Padding { top: 6.0, left: 8.0, ..iced::Padding::ZERO });
    let mut list = column![name].spacing(2);
    for (magnet, label) in [(Magnet::Off, msg("drawing.toolbar.magnet.off", "Off")), (Magnet::Weak, msg("drawing.toolbar.magnet.weak", "Weak")), (Magnet::Strong, msg("drawing.toolbar.magnet.strong", "Strong"))] {
        let tick: Element<'a, Message> = if now == magnet { glyph(&glyphs::CHECK, 14.0, p.text_muted) } else { Space::new().into() };
        let line = row![text(label).size(13).width(Length::Fill), container(tick).width(14)].spacing(8).align_y(Alignment::Center);
        list = list.push(
            button(container(line).center_y(Length::Fill))
                .width(Length::Fill)
                .height(26)
                .padding(iced::Padding { left: 8.0, right: 10.0, ..iced::Padding::ZERO })
                .style(controls::face(p, None, p.text_muted, Color::TRANSPARENT, 4.0))
                .on_press(Message::Drawing(DrawingMsg::SetMagnet(magnet))),
        );
    }
    opaque(container(list).width(158).padding(5).style(controls::popup(p, p.strong, 6.0)))
}

/// Where the chart bar starts, in window coordinates.
fn bar_origin(app: &App) -> Point {
    let rail = if app.rail_hidden { 16.0 } else { 44.0 };
    Point::new(rail + 3.0, 41.0)
}

/// Where the timeframe list starts on the bar: under its button, the last of the timeframes.
fn timeframe_left(app: &App) -> f32 {
    let bar = app.bar_cell();
    let (list, chips) = crate::ui::chart_bar::timeframes_of(app.starred_at_open.clone(), bar, app);
    let symbol = crate::ui::chart_bar::symbol_width(&bar.engine.symbol.ticker);
    symbol + 11.2 + if list.is_empty() { 0.0 } else { chips - 18.0 }
}

/// The open menu, and its open submenu, where today's app shows them.
pub fn layer<'a>(app: &'a App, window: &str, menu: &Menu, p: ChartPalette) -> Vec<(Point, Element<'a, Message>)> {
    let size = app.window_size(window);
    let bar = bar_origin(app);
    // The symbol button grows with its text.
    let under = app.bar_cell();
    let chips = crate::ui::chart_bar::timeframes_of(app.favorite_timeframes(), under, app).1;
    let grow = crate::ui::chart_bar::symbol_width(&under.engine.symbol.ticker) - 72.8;
    let pointer = app.menu_at;
    let fit = |at: Point, w: f32, h: f32| {
        Point::new(at.x.min(size.width - w - 4.0).max(4.0), at.y.min(size.height - h - 4.0).max(4.0))
    };
    let placed = |entries: Vec<Entry<'a, Message>>, look: Look, width: f32, at: Point| {
        let height = controls::menu_height(&entries, look);
        let at = fit(at, width, height.min(size.height - 8.0));
        vec![(at, controls::menu(entries, look, width, size.height - at.y - 4.0, p))]
    };
    match menu {
        Menu::Timeframe => {
            let entries = timeframe(app, p);
            let at = Point::new(bar.x + timeframe_left(app), bar.y + 34.0);
            vec![(at, controls::menu(entries, Look::Values, 93.3, 540.0f32.min(size.height - at.y - 4.0), p))]
        }
        Menu::More => {
            use crate::ui::chart_bar::labelled_width;
            // Everything before the button, with the words of its neighbours in this language.
            let words = labelled_width(under, msg("toolbar.indicators", "Indicators")) + if app.platform.trades() { labelled_width(under, msg("toolbar.replay", "Replay")) } else { 0.0 };
            let at = Point::new(bar.x + 101.0 + words + grow + chips, bar.y + 29.8);
            let mut out = placed(more(app, p), Look::Plain, 220.0, at);
            if let Some(sub) = app.submenu {
                let (dx, dy) = match sub {
                    Sub::Style => (6.0, 41.2),
                    Sub::Layout => (6.5, 68.8),
                    Sub::Presets => (2.2, 101.2),
                    Sub::Alerts => (2.2, 129.2),
                    Sub::Templates => (6.2, 181.2),
                    Sub::Labels | Sub::Levels => (0.0, 0.0),
                };
                out.push((Point::new(out[0].0.x + dx, out[0].0.y + dy), submenu(app, sub, p)));
            }
            out
        }
        Menu::Price(bits) => placed(context(app, bits.map(f64::from_bits), p), Look::Boxed, 228.5, pointer),
        Menu::Legend(instance) => {
            let send = |m| Message::Legend(app.active.clone(), m);
            let mut list = Vec::new();
            let name = |i: &str| {
                let shown = app.shown_indicators().into_iter().find(|s| s.0 == i).map(|s| s.1);
                shown.unwrap_or_else(|| msg("data.volume", "Volume").into())
            };
            let front = app.neighbour(instance, true).map(|next| match next {
                None => msg("legend.front", "Bring in front of price").to_string(),
                Some(i) => msg("legend.front_of", "Bring in front of {}").replace("{}", &name(&i)),
            });
            let back = app.neighbour(instance, false).map(|next| match next {
                None => msg("legend.behind", "Send behind price").to_string(),
                Some(i) => msg("legend.behind_of", "Send behind {}").replace("{}", &name(&i)),
            });
            list.extend([(front, true), (back, false)].into_iter().filter_map(|(label, up)| Some(plain(label?, Some(send(LegendMsg::Stack(instance.clone(), up)))))));
            if !list.is_empty() {
                list.push(Entry::Separator);
            }
            list.push(mark(msg("legend.values", "Indicator values"), app.view_state.legend.1, send(LegendMsg::Values), p));
            placed(list, Look::Values, 220.0, pointer)
        }
        Menu::Time => {
            let settings = |tab| Some(Message::Dialog(DialogMsg::OpenChartAt(tab)));
            let list = vec![plain(msg("axis.time_zone", "Time zone…"), settings(1)), plain(msg("axis.more", "More settings…"), settings(0))];
            placed(list, Look::Values, 180.0, Point::new(pointer.x, pointer.y - 70.0))
        }
        Menu::Axis(pane) => {
            let mut out = placed(axis(app, pane), Look::Values, 210.3, Point::new(pointer.x - 210.3, pointer.y));
            if let Some(sub @ (Sub::Labels | Sub::Levels)) = app.submenu {
                // Left of the menu, beside its row.
                let dy = if sub == Sub::Labels { 235.0 } else { 265.0 };
                let at = fit(Point::new(out[0].0.x - 204.0, out[0].0.y + dy), 200.0, if sub == Sub::Labels { 102.0 } else { 42.0 });
                out.push((at, controls::menu(axis_sub(app, sub), Look::Values, 200.0, 200.0, p)));
            }
            out
        }
        Menu::Tab(id) => placed(tab(app, window, id), Look::Values, 180.0, pointer),
        // These hang from their buttons on the replay bar.
        Menu::Goto | Menu::Interval => Vec::new(),
        Menu::Platform => vec![(Point::new(crate::state::tabs_app::LEFT, 38.0), opaque(crate::ui::platform_view::menu(app, p)))],
        Menu::Account => {
            let body = crate::ui::trade_view::account_menu(app, p);
            let card = container(body).width(240).padding([10, 12]).style(controls::popup(p, p.border, 6.0));
            vec![(Point::new(size.width - 244.0 - crate::state::window_frame::BUTTONS, 34.8), opaque(card))]
        }
    }
}

/// A press outside a menu closes it.
pub fn outside<'a>(message: Message) -> Element<'a, Message> {
    opaque(mouse_area(Space::new().width(Length::Fill).height(Length::Fill)).on_press(message).on_right_press(Message::CloseMenu))
}
