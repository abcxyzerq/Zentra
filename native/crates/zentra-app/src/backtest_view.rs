//! The Backtest panel and its Setup dialog.

use std::borrow::Cow;
use std::hash::{Hash, Hasher};

use iced::widget::{Column, Row, Space, column, container, row, scrollable, text, text_input};
use iced::{Padding, Alignment, Color, Element, Length, Point, Size, Task};
use serde_json::Value;
use zentra_algo::compare::MAX_COMPARED;
use zentra_algo::oos::{Spans, split_time};
use zentra_algo::properties::strategy_prop_schema;
use zentra_algo::script::{InputSpec, InputType};
use zentra_algo::sweep::{RankBy, choice_options, is_numeric_sweepable, sweepable};
use zentra_chart::ChartPalette;
use zentra_journal::format as fmt;

use super::backtest_results::{head_figures, signed_pct, slot_color, tone, CompareEntry, OosData, OosMarket, ResultMsg, ResultOut, ResultsUi, Shown};
use crate::icons::button::button;
use crate::i18n::{msg, translated};
use crate::icons::controls::{self, face, semibold};
use crate::icons::glyphs::{self, Shape, glyph};
use crate::state::backtest_app::{PAGE, Action, BacktestMsg as B, BacktestUi, Field, Format, Kind, Picker, Section, SweepView, TIMEFRAMES, best_of_markets, cut_label, grouped, iso_day, notes_of, title_of, value_text};
use crate::state::backtest_job::{MarketRun, StrategyResult, display_symbol, short_date, tf_label};
use crate::state::backtest_settings::{PRESETS, Tab};
use crate::state::{App, Message, RightPanel};

type El<'a> = Element<'a, Message>;

const DIALOG: (f32, f32) = (900.0, 630.0);
const NAV: f32 = 190.0;

fn send(m: B) -> Message {
    Message::Backtest(m)
}

fn t<'a>(content: impl text::IntoFragment<'a>, size: f32, color: Color) -> iced::widget::Text<'a> {
    text(content).size(size).color(color)
}

fn strong<'a>(content: impl text::IntoFragment<'a>, size: f32, color: Color) -> iced::widget::Text<'a> {
    t(content, size, color).font(semibold())
}

/// What the result views borrow.
#[derive(Default)]
struct Views {
    shown: Option<Shown>,
    compare: Vec<CompareEntry>,
    oos: Option<OosData>,
}

/// One run as the result views take it. Its id stays the same while its report does.
fn shown_of(ui: &BacktestUi, result: &StrategyResult, run: &MarketRun) -> Option<Shown> {
    let mut hash = std::hash::DefaultHasher::new();
    (ui.serial, &result.id, run.key()).hash(&mut hash);
    Some(Shown {
        id: hash.finish(),
        name: result.name.clone(),
        symbol: run.symbol.clone(),
        timeframe: run.timeframe.clone(),
        from: run.first,
        to: run.to,
        digits: run.spec.digits,
        props: result.props.clone(),
        detail: result.details.get(&run.key())?.clone(),
    })
}

fn oos_of(ui: &BacktestUi) -> Option<OosData> {
    let result = ui.result()?;
    let split = result.split?;
    if result.split_stats.is_empty() || !ui.swept() {
        return None;
    }
    let capital = result.props.capital;
    let pct = |v: f64| v / capital * 100.0;
    let mut keys: Vec<&String> = result.split_stats.keys().collect();
    keys.sort();
    let markets = keys
        .into_iter()
        .map(|key| {
            let (symbol, tf) = key.rsplit_once('|').unwrap_or((key, ""));
            OosMarket { label: format!("{} {}", display_symbol(symbol), tf_label(tf)), stats: result.split_stats[key].clone(), axes: result.axes.clone() }
        })
        .collect();
    let best = result.runs.first().and_then(|r| r.figures.split.as_ref()).map(|s| (pct(s.is.net), pct(s.oos.net)));
    let best_holding = result
        .runs
        .iter()
        .find(|r| ui.check(result, r).is_some_and(|c| c.cut.is_none()))
        .and_then(|r| r.figures.split.as_ref())
        .map(|s| (pct(s.is.net), pct(s.oos.net), s.oos.profit_factor));
    Some(OosData {
        markets,
        split,
        spans: Spans { is: (split - result.from) as f64, oos: (result.to - split) as f64 },
        capital,
        rules: ui.settings.rules,
        best,
        best_holding,
        hide_overfit: ui.settings.hide_overfit,
    })
}

fn views(ui: &BacktestUi) -> Option<&Views> {
    ui.views
        .get_or_init(|| {
            let shown = ui.result().zip(ui.run()).and_then(|(result, run)| shown_of(ui, result, run));
            let compared: Vec<&StrategyResult> = ui.results.iter().filter(|r| ui.settings.strategies.contains(&r.id)).collect();
            let compare = if compared.len() < 2 {
                Vec::new()
            } else {
                compared
                    .into_iter()
                    .map(|result| CompareEntry {
                        id: result.id.clone(),
                        name: result.name.clone(),
                        slot: ui.settings.slots.get(&result.id).copied().unwrap_or(0),
                        markets: best_of_markets(result).filter_map(|run| shown_of(ui, result, run)).collect(),
                    })
                    .collect()
            };
            Box::new(Views { shown, compare, oos: oos_of(ui) })
        })
        .downcast_ref()
}

fn views_state(app: &App) -> Option<&ResultsUi> {
    app.backtest
        .views_state
        .get_or_init(|| {
            let mut state = ResultsUi::default();
            state.zone = app.journal_zone();
            let prop = &app.backtest.settings.prop;
            state.mc.prop = prop.on;
            state.mc.levels = [prop.max_loss, prop.target1, prop.target2];
            Box::new(state)
        })
        .downcast_ref()
}

/// A result view's input, handled here: the state module does not know these types.
fn result_input(m: ResultMsg) -> Message {
    send(B::Results(Action(std::sync::Arc::new(move |app: &mut App| {
        let m = m.clone();
        views_state(app);
        let Some(state) = app.backtest.views_state.get_mut().and_then(|s| s.downcast_mut::<ResultsUi>()) else { return Task::none() };
        let out = state.update(m);
        let job = state.take_job();
        let next = state.animating().then(|| state.tick());
        let (on, [max_loss, target1, target2]) = (state.mc.prop, state.mc.levels);
        app.backtest.ticking = next.map(|m| action(result_input(m)));
        app.backtest_prop(on, max_loss, target1, target2);
        match out {
            Some(ResultOut::ShowTrade(opened, closed)) => app.backtest_show_trade(opened, closed),
            Some(ResultOut::Rules(rules)) => app.backtest_rules(rules),
            Some(ResultOut::HideOverfit(on)) => app.backtest_hide_overfit(on),
            Some(ResultOut::Focus(id)) => app.backtest_focus(&id),
            None => {}
        }
        job.map_or_else(Task::none, |job| Task::perform(async move { tokio::task::spawn_blocking(job).await.ok() }, |m| m.map_or(Message::CloseMenu, result_input)))
    }))))
}

fn action(m: Message) -> Action {
    match m {
        Message::Backtest(B::Results(action)) => action,
        _ => Action(std::sync::Arc::new(|_: &mut App| Task::none())),
    }
}

fn dot<'a>(color: Color) -> El<'a> {
    container(Space::new().width(8).height(8))
        .style(move |_| container::Style { background: Some(color.into()), border: iced::border::rounded(4), ..Default::default() })
        .into()
}

fn line<'a>(p: ChartPalette) -> El<'a> {
    container(Space::new().width(Length::Fill).height(1)).style(move |_| container::Style { background: Some(p.border.into()), ..Default::default() }).into()
}

fn card<'a>(body: Column<'a, Message>, p: ChartPalette) -> El<'a> {
    container(body)
        .padding(Padding { top: 11.0, right: 13.0, bottom: 11.0, left: 13.0 })
        .width(Length::Fill)
        .style(move |_| container::Style { border: iced::Border { color: p.border, width: 1.0, radius: 6.0.into() }, ..Default::default() })
        .into()
}

fn filled<'a>(content: impl Into<El<'a>>, color: Color, radius: f32) -> iced::widget::Container<'a, Message> {
    container(content).style(move |_| container::Style { background: Some(color.into()), border: iced::border::rounded(radius), ..Default::default() })
}

/// A button of the setup row and of the toolbar, 32 high.
fn boxed<'a>(content: impl Into<El<'a>>, on: Option<Message>, pressed: bool, p: ChartPalette) -> El<'a> {
    boxed_with(10.0, content, on, pressed, p)
}

fn boxed_with<'a>(side: f32, content: impl Into<El<'a>>, on: Option<Message>, pressed: bool, p: ChartPalette) -> El<'a> {
    button(container(content).center_y(Length::Fill))
        .height(32)
        .padding([0.0, side])
        .style(face(p, pressed.then_some(p.selected), if pressed { p.bright } else { p.text }, p.border, 6.0))
        .on_press_maybe(on)
        .into()
}

fn chip<'a>(label: impl text::IntoFragment<'a>, pressed: bool, on: Message, p: ChartPalette) -> El<'a> {
    button(t(label, 11.5, if pressed { p.bright } else { p.text_muted }))
        .padding([4, 9])
        .style(face(p, pressed.then_some(p.selected), p.text, if pressed { p.accent } else { p.border }, 6.0))
        .on_press(on)
        .into()
}

fn link<'a>(label: impl text::IntoFragment<'a>, on: Message, p: ChartPalette) -> El<'a> {
    button(t(label, 11.5, p.accent_text)).padding(0).style(face(p, None, p.accent_text, Color::TRANSPARENT, 4.0)).on_press(on).into()
}

fn quiet<'a>(label: impl text::IntoFragment<'a>, on: Message, p: ChartPalette) -> El<'a> {
    button(t(label, 11.5, p.text_muted)).padding(0).style(face(p, None, p.text_muted, Color::TRANSPARENT, 4.0)).on_press(on).into()
}

fn tool<'a>(shape: &'static Shape, on: Message, p: ChartPalette) -> El<'a> {
    button(container(glyph(shape, 16.0, p.text_muted)).center(Length::Fill)).width(30).height(30).padding(0).style(face(p, None, p.text_muted, Color::TRANSPARENT, 6.0)).on_press(on).into()
}

/// A dialog button, 30 high: filled for the main action, else edged or bare.
fn action_button<'a>(label: impl text::IntoFragment<'a>, on: Option<Message>, fill: Option<Color>, ink: Color, edge: Color, p: ChartPalette) -> El<'a> {
    button(container(t(label, 13.0, ink)).center_y(Length::Fill)).height(30).padding([0, 13]).style(face(p, fill, ink, edge, 6.0)).on_press_maybe(on).into()
}

/// Run and Stop.
fn primary<'a>(label: impl text::IntoFragment<'a>, ink: Color, on: Option<Message>, p: ChartPalette) -> El<'a> {
    let ink = if on.is_some() { ink } else { ink.scale_alpha(0.5) };
    button(container(strong(label, 13.0, ink)).center_y(Length::Fill)).height(32).padding([0, 20]).style(face(p, Some(p.selected), ink, Color::TRANSPARENT, 6.0)).on_press_maybe(on).into()
}

fn count(n: usize, one: &'static str, many: &'static str) -> String {
    (if n == 1 { one } else { many }).replace("{}", &grouped(n as f64))
}

/// Whether the panel lies over the charts.
pub fn covers(app: &App) -> bool {
    app.right_panel == RightPanel::Backtest && app.backtest.full && !app.home()
}

/// The running sweep's batch goes to the live simulation.
fn feed_live(app: &mut App) {
    views_state(app);
    let Some(state) = app.backtest.views_state.get_mut().and_then(|s| s.downcast_mut::<ResultsUi>()) else { return };
    if let Some((capital, batch)) = app.backtest.live.take() {
        state.live(batch, capital);
    }
    if app.backtest.running.is_none() {
        state.live_end();
    }
    let next = state.animating().then(|| state.tick());
    app.backtest.ticking = next.map(|m| action(result_input(m)));
}

/// The result tabs, and the dock and close buttons: the panel's first row, or in the header while
/// the panel covers the charts.
pub fn tabs<'a>(app: &'a App, p: ChartPalette) -> El<'a> {
    let ui = &app.backtest;
    let mut tabs = Row::new().align_y(Alignment::Center);
    if ui.results.is_empty() {
        tabs = tabs.push(container(strong(msg("toolbar.backtest", "Backtest"), 13.0, p.text)).height(30).center_y(30));
    } else {
        let comparing = views(ui).is_some_and(|v| v.compare.len() >= 2);
        let trades = ui.detail().map(|d| d.report.stats.trades);
        let runs = ui.result().map(|r| r.total as usize);
        for (id, label, badge, shown) in [
            (Tab::Compare, msg("backtest.tab.compare", "Compare"), None, comparing),
            (Tab::Performance, msg("backtest.tab.performance", "Performance"), None, true),
            (Tab::Trades, msg("backtest.tab.trades", "Trades"), trades, true),
            (Tab::Simulation, msg("backtest.tab.simulation", "Simulation"), None, true),
            (Tab::Sweep, msg("backtest.tab.sweep", "Sweep"), runs, ui.swept()),
        ] {
            if !shown {
                continue;
            }
            let on = id == ui.settings.tab;
            let mut inside = row![strong(label, 13.0, if on { p.bright } else { p.text_muted })].spacing(6).align_y(Alignment::Center);
            if let Some(n) = badge {
                inside = inside.push(filled(strong(grouped(n as f64), 10.0, p.text_muted), Color { a: 0.06, ..p.bright }, 8.0).padding([1, 5]));
            }
            let tab = button(container(inside).center_y(Length::Fill)).height(36).padding([0, 12]);
            tabs = tabs.push(tab.style(face(p, on.then_some(Color { a: 0.06, ..p.bright }), p.bright, Color::TRANSPARENT, 6.0)).on_press(send(B::Tab(id))));
        }
    }
    let cover = if ui.full { &glyphs::DOCK } else { &glyphs::COVER };
    // In a tab of its own there is nothing to dock beside, and the tab has the close button.
    let buttons = if app.front_tool().is_some() {
        row![]
    } else {
        row![tool(cover, send(B::Full), p), tool(&glyphs::CROSS, Message::ToggleRightPanel(RightPanel::Backtest), p)].spacing(2)
    };
    if ui.full {
        row![tabs, buttons].spacing(2).align_y(Alignment::Center).into()
    } else {
        let tabs = scrollable(tabs).direction(scrollable::Direction::Horizontal(scrollable::Scrollbar::hidden())).width(Length::Fill);
        row![tabs, buttons].align_y(Alignment::Center).padding([8, 10]).into()
    }
}

pub fn panel<'a>(app: &'a App, width: f32, p: ChartPalette) -> El<'a> {
    app.backtest.live_hook.get_or_init(|| feed_live);
    let ui = &app.backtest;
    let has = !ui.results.is_empty();
    let live = views_state(app).filter(|_| ui.running.is_some() && ui.settings.tab == Tab::Simulation);
    let body: El<'a> = match live {
        Some(state) => state.live_simulation(width - 2.0, p).map(result_input),
        None if has => results(app, width, p),
        None => empty(app, p),
    };
    let body = container(body).width(Length::Fill).height(Length::Fill).style(move |_| container::Style { background: Some(p.over(p.bg).into()), ..Default::default() });
    let mut inner = Column::new();
    if !ui.full {
        inner = inner.push(tabs(app, p)).push(line(p));
    }
    let inner = inner.push(setup_row(app, p)).push(line(p)).push(body);
    let ground = p.over(if ui.full { p.bg } else { p.elevated });
    let edge = container(Space::new().width(1).height(Length::Fill)).style(move |_| container::Style { background: Some(p.border.into()), ..Default::default() });
    container(row![edge, inner]).width(width).height(Length::Fill).style(move |_| container::Style { background: Some(ground.into()), ..Default::default() }).into()
}

fn setup_row<'a>(app: &'a App, p: ChartPalette) -> El<'a> {
    let ui = &app.backtest;
    let ids = app.backtest_picked();
    let symbols = app.backtest_symbols();
    let timeframes = app.backtest_timeframes();
    let (from, to) = app.backtest_range();
    let zone = app.journal_zone();
    // The full page has more room.
    let (side, gap) = if ui.full { (13.0, 8.0) } else { (10.0, 6.0) };
    let field = |section: Section, content: El<'a>| boxed_with(side, content, Some(send(B::OpenSetup(section))), false, p);
    let label = |s: String| -> El<'a> { t(s, 13.0, p.text).into() };

    let strategies: El<'a> = match ids.as_slice() {
        [] => strong(msg("backtest.pick", "Pick a strategy"), 13.0, p.bright).into(),
        [one] => strong(app.scripts.get(one).map(|s| s.name.clone()).unwrap_or_default(), 13.0, p.bright).into(),
        many => {
            let dots = many.iter().fold(Row::new().spacing(3), |r, id| r.push(dot(slot_color(ui.settings.slots.get(id).copied().unwrap_or(0), p))));
            row![dots, strong(msg("backtest.n_strategies", "{} strategies").replace("{}", &many.len().to_string()), 13.0, p.bright)].spacing(6).align_y(Alignment::Center).into()
        }
    };
    let range = if ui.settings.preset != "custom" {
        ui.settings.preset.clone()
    } else {
        format!("{} – {}", short_date(from, zone), short_date(to, zone))
    };
    let mut fields: Vec<El<'a>> = vec![
        field(Section::Strategies, strategies),
        field(Section::Markets, label(if let [one] = symbols.as_slice() { display_symbol(one).into() } else { msg("backtest.n_symbols", "{} symbols").replace("{}", &symbols.len().to_string()) })),
        field(Section::Markets, label(if let [one] = timeframes.as_slice() { tf_label(one) } else { msg("backtest.n_timeframes", "{} timeframes").replace("{}", &timeframes.len().to_string()) })),
        field(Section::Markets, label(range)),
        field(Section::Props, label(msg("backtest.properties", "Properties").into())),
    ];
    if ids.iter().any(|id| app.backtest_combos(id) > 1.0) {
        fields.push(field(Section::Optimize, label(format!("{} {}", msg("backtest.sweep_word", "Sweep"), grouped(app.backtest_total())))));
    }
    if ui.settings.oos_on {
        fields.push(field(Section::Oos, label(format!("OOS {}%", (ui.settings.oos_pct * 100.0).round()))));
    }
    let fields = fields.into_iter().fold(Row::new().spacing(gap), Row::push);

    let run: El<'a> = if ui.running.is_some() {
        primary(msg("backtest.stop", "Stop"), p.down_text, Some(send(B::Stop)), p)
    } else {
        primary(msg("backtest.run", "Run"), p.accent_text, (!ids.is_empty()).then(|| send(B::Run)), p)
    };
    let ready = ui.detail().is_some();
    let ink = if ready { p.bright } else { p.text.scale_alpha(0.45) };
    let mut face_of = row![glyph(&glyphs::DOWNLOAD, 13.0, ink)].spacing(6).align_y(Alignment::Center);
    if ui.full {
        face_of = face_of.push(t(msg("backtest.export", "Export"), 13.0, ink));
    }
    let export = button(container(face_of).center_y(Length::Fill))
        .height(32)
        .padding([0, 10])
        .style(face(p, ui.export_menu.then_some(p.selected), ink, Color::TRANSPARENT, 6.0))
        .on_press_maybe(ready.then(|| send(B::ExportMenu(!ui.export_menu))));
    let export = controls::popover_end(export, (ui.export_menu && ready).then(|| export_menu(app, p)), send(B::ExportMenu(false)));
    let actions = row![export, run].spacing(6).align_y(Alignment::Center);

    if ui.full {
        let row = row![fields, status(app, p), actions].spacing(6).align_y(Alignment::Center);
        return container(row).padding(Padding { top: 8.0, right: 8.0, bottom: 8.0, left: 13.0 }).into();
    }
    let top = row![container(fields.wrap().vertical_spacing(6)).width(Length::Fill), actions].spacing(6).align_y(Alignment::Center);
    column![top, status(app, p)].spacing(6).padding(Padding { top: 8.0, right: 10.0, bottom: 9.0, left: 10.0 }).into()
}

/// What the run is doing, or did.
fn status<'a>(app: &'a App, p: ChartPalette) -> El<'a> {
    let ui = &app.backtest;
    if let Some(progress) = &ui.running {
        let share = if progress.total > 0 { (progress.done as f32 / progress.total as f32).min(1.0) } else { 0.0 };
        let what = if progress.total > 1 {
            msg("backtest.progress", "{} / {} runs").replacen("{}", &grouped(progress.done as f64), 1).replacen("{}", &grouped(progress.total as f64), 1)
        } else {
            msg("backtest.running", "Running").into()
        };
        let text_line = if progress.label.is_empty() { what } else { format!("{what} · {}", progress.label) };
        let part = (share * 1000.0) as u16;
        let done = filled(Space::new().width(Length::Fill).height(3), p.accent, 2.0).width(Length::FillPortion(part.max(1)));
        let bar = filled(row![done, Space::new().width(Length::FillPortion(1000 - part.min(999)))], p.border, 2.0);
        return column![
            row![t(text_line, 12.0, p.text).width(Length::Fill), t(format!("{}%", (share * 100.0).floor()), 12.0, p.text_muted)],
            bar
        ]
        .spacing(4)
        .width(Length::Fill)
        .into();
    }
    let status = app.backtest_status();
    if status.text.is_empty() {
        return Space::new().width(Length::Fill).height(17).into();
    }
    let ink = match status.kind {
        Kind::Info => p.text_muted,
        Kind::Warn => p.warning,
        Kind::Error => p.down_text,
    };
    let spot = if matches!(status.kind, Kind::Info) { p.text.scale_alpha(0.35) } else { ink };
    let mark = filled(Space::new().width(6).height(6), spot, 3.0);
    let shown = row![mark, t(status.text, 12.0, ink).line_height(1.4)].spacing(6).padding([0, 1]).align_y(Alignment::Center);
    let notes = notes_of(&ui.results);
    let shown: El<'a> = if notes.is_empty() {
        shown.into()
    } else {
        iced::widget::tooltip(shown, container(t(notes.join("\n"), 12.0, p.text)).padding(8).max_width(560.0).style(controls::popup(p, p.border, 6.0)), iced::widget::tooltip::Position::Bottom).into()
    };
    container(shown).width(Length::Fill).into()
}

fn export_menu<'a>(app: &'a App, p: ChartPalette) -> El<'a> {
    let ui = &app.backtest;
    let comparing = ui.results.len() >= 2;
    let one = ui.result().map(|r| r.name.clone()).unwrap_or_default();
    let names = [msg("backtest.fmt.xlsx", "Excel workbook (.xlsx)"), msg("backtest.fmt.html", "HTML report (.html)"), msg("backtest.fmt.xml", "SpreadsheetML (.xml)")];
    let item = |label: String, m: B| -> El<'a> {
        button(t(label, 13.0, p.text)).width(Length::Fill).padding([7, 10]).style(face(p, None, p.text, Color::TRANSPARENT, 4.0)).on_press(send(m)).into()
    };
    let mut list = Column::new();
    if comparing {
        for (format, name) in Format::ALL.into_iter().zip(names) {
            let label = msg("backtest.export.compare", "Comparison of {} · {}").replacen("{}", &ui.results.len().to_string(), 1).replacen("{}", name, 1);
            list = list.push(item(label, B::Export(true, format)));
        }
        list = list.push(line(p));
    }
    for (format, name) in Format::ALL.into_iter().zip(names) {
        let label = if comparing { msg("backtest.export.only", "{} only · {}").replacen("{}", &one, 1).replacen("{}", name, 1) } else { name.to_string() };
        list = list.push(item(label, B::Export(false, format)));
    }
    container(list).width(if comparing { 340.0 } else { 240.0 }).padding(6).style(controls::popup(p, p.border, 6.0)).into()
}

fn empty<'a>(app: &'a App, p: ChartPalette) -> El<'a> {
    let hint = if app.backtest_strategies().is_empty() {
        msg("backtest.empty.none", "Create a strategy in the Script panel first.")
    } else {
        msg("backtest.empty.pick", "Pick a strategy and click Run.")
    };
    container(column![strong(msg("backtest.empty.title", "Backtest a strategy"), 13.0, p.text), t(hint, 13.0, p.text_muted)].spacing(4).align_x(Alignment::Center))
        .center(Length::Fill)
        .into()
}

fn results<'a>(app: &'a App, width: f32, p: ChartPalette) -> El<'a> {
    let ui = &app.backtest;
    let (Some(data), Some(state)) = (views(ui), views_state(app)) else { return Space::new().into() };
    let tab = ui.settings.tab;
    let inner = width - 2.0;
    let page: El<'a> = match (tab, &data.shown) {
        (Tab::Compare, _) if data.compare.len() >= 2 => state.compare(&data.compare, data.oos.as_ref(), inner, p).map(result_input),
        (Tab::Sweep, _) if ui.swept() => sweep(app, width, p),
        (Tab::Trades, Some(run)) => state.trades(run, inner, app.window_size(&app.focus).height, p).map(result_input),
        (Tab::Simulation, Some(run)) => state.simulation(run, inner, p).map(result_input),
        (_, Some(run)) => state.performance(run, inner, p).map(result_input),
        _ => Space::new().into(),
    };
    // The result views scroll themselves; the sweep page is this file's.
    let body: El<'a> = if tab == Tab::Sweep { scrollable(page).id(PAGE).width(Length::Fill).height(Length::Fill).direction(controls::scrollbar()).style(controls::scroll_style(p)).into() } else { container(page).height(Length::Fill).into() };
    let several = ui.results.len() > 1 || ui.swept();
    if tab == Tab::Compare || !several {
        return body;
    }
    column![view_bar(app, p), line(p), body].into()
}

/// The strategy and run on view, over the tabs' pages.
fn view_bar<'a>(app: &'a App, p: ChartPalette) -> El<'a> {
    let ui = &app.backtest;
    let Some(result) = ui.result() else { return Space::new().into() };
    let slot = ui.settings.slots.get(&result.id).copied().unwrap_or(0);
    let mut facts = String::new();
    if let Some(run) = ui.run() {
        facts = format!("{} {}", display_symbol(&run.symbol), tf_label(&run.timeframe));
        for axis in &result.axes {
            if let Some(v) = run.inputs.get(axis.key()) {
                facts += &format!(" · {} {}", title_of(&result.schema, axis.key()), value_text(v));
            }
        }
    }
    let several = ui.results.len() > 1;
    let head = button(container(row![dot(slot_color(slot, p)), strong(result.name.clone(), 13.0, p.bright), t(facts, 13.0, p.text_muted)].spacing(6).align_y(Alignment::Center)).center_y(Length::Fill))
        .height(26)
        .padding([0, 8])
        .style(face(p, None, p.text, Color::TRANSPARENT, 4.0))
        .on_press_maybe(several.then(|| send(B::ViewMenu(!ui.view_menu))));
    let menu = ui.view_menu.then(|| {
        let list = ui.results.iter().fold(Column::new(), |list, r| {
            list.push(button(t(r.name.clone(), 13.0, p.text)).width(Length::Fill).padding([7, 10]).style(face(p, (r.id == result.id).then_some(p.selected), p.text, Color::TRANSPARENT, 4.0)).on_press(send(B::View(r.id.clone()))))
        });
        El::from(container(list).width(240).padding(6).style(controls::popup(p, p.border, 6.0)))
    });
    let head = controls::popover(head, menu, send(B::ViewMenu(false)));
    let mut bar = column![].spacing(4);
    let figures = (ui.settings.tab == Tab::Sweep).then(|| views(ui).and_then(|v| v.shown.as_ref())).flatten().map(|shown| {
        head_figures(shown, p)
            .into_iter()
            .fold(Row::new().spacing(20), |r, (label, value, ink)| r.push(row![t(label, 13.0, p.text_muted), strong(value, 13.0, ink)].spacing(5)))
    });
    bar = match figures {
        Some(figures) if ui.full => bar.push(row![head, figures].spacing(20).align_y(Alignment::Center)),
        Some(figures) => bar.push(head).push(container(figures.wrap().vertical_spacing(2)).padding([0, 8])),
        None => bar.push(head),
    };
    let pad = if ui.full { Padding { top: 6.0, right: 12.0, bottom: 6.0, left: 12.0 } } else { Padding { top: 3.0, right: 6.0, bottom: 5.0, left: 6.0 } };
    container(bar).padding(pad).width(Length::Fill).into()
}

fn rank_label(r: RankBy) -> &'static str {
    match r {
        RankBy::Net => msg("backtest.rank.net", "Net P&L"),
        RankBy::ProfitFactor => msg("backtest.rank.pf", "Profit factor"),
        RankBy::WinRate => msg("backtest.rank.win", "Win rate"),
        RankBy::Drawdown => msg("backtest.rank.dd", "Drawdown"),
    }
}

/// An option of a select: the saved value and what is shown.
#[derive(Debug, Clone, PartialEq)]
struct Opt<T> {
    value: T,
    label: String,
}

impl<T> std::fmt::Display for Opt<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.label)
    }
}

/// The app's select: a face, and its list over the page.
#[allow(clippy::too_many_arguments)]
fn select<'a, T: Clone + PartialEq + 'a>(app: &'a App, id: String, options: Vec<Opt<T>>, chosen: &T, on: impl Fn(T) -> Message, width: f32, height: f32, p: ChartPalette) -> El<'a> {
    let open = app.backtest.open_select.as_deref() == Some(id.as_str());
    let label = options.iter().find(|o| &o.value == chosen).map(|o| o.label.clone()).unwrap_or_default();
    let size = if height > 27.0 { 13.0 } else { 12.0 };
    let face_of = controls::sized_select(&label, width, height, size, open, send(B::OpenSelect((!open).then_some(id))), p);
    let list = open.then(|| controls::select_list(options.into_iter().map(|o| (o.label, &o.value == chosen, on(o.value))).collect(), width, p));
    controls::popover(face_of, list, send(B::OpenSelect(None)))
}

/// A text or number box, `2 * pad` above its line: 34 high and semibold for inputs, else small.
fn typed<'a>(app: &'a App, field: Field, saved: String, placeholder: &str, width: f32, pad: f32, p: ChartPalette) -> El<'a> {
    let value = app.backtest.drafts.get(&field).cloned().unwrap_or(saved);
    let input = controls::field(placeholder, &value, move |s| send(B::Typed(field.clone(), s)), p).line_height(1.3).width(width);
    if pad >= 7.0 { input.size(14).font(semibold()).padding([pad, 9.0]).into() } else { input.size(12).padding([pad, 8.0]).into() }
}

fn sweep<'a>(app: &'a App, width: f32, p: ChartPalette) -> El<'a> {
    let ui = &app.backtest;
    let Some(result) = ui.result() else { return Space::new().into() };
    let filter = ui.filter();
    let (rows, matched) = ui.sweep_rows();

    let views = [(SweepView::All, msg("backtest.view.all", "All Runs")), (SweepView::Best, msg("backtest.view.best", "Best / Symbol")), (SweepView::Matrix, msg("backtest.view.matrix", "Matrix"))];
    let track = views.into_iter().fold(Row::new().spacing(2), |r, (v, label)| {
        let on = ui.sweep_view == v;
        let cell = button(container(t(label, 12.0, if on { p.bright } else { p.text_muted }).font(controls::medium())).center_y(Length::Fill)).height(24).padding([0, 10]);
        r.push(cell.style(face(p, on.then_some(Color { a: 0.1, ..p.bright }), p.text, Color::TRANSPARENT, 5.0)).on_press(send(B::SweepView(v))))
    });
    let track = filled(track, Color { a: 0.04, ..p.bright }, 7.0).padding(2);
    let counted = if ui.sweep_view == SweepView::Matrix {
        count(matched, msg("backtest.matching_one", "{} matching run"), msg("backtest.matching_many", "{} matching runs"))
    } else {
        msg("backtest.shown_of", "{} / {} runs").replacen("{}", &rows.len().to_string(), 1).replacen("{}", &matched.to_string(), 1)
    };
    let ranks = RankBy::ALL.iter().map(|&(r, _)| Opt { value: r, label: format!("{}: {}", msg("backtest.sort", "Sort"), rank_label(r)) }).collect();
    let limits = [25, 50, 100, 0].into_iter().map(|n| Opt { value: n, label: if n == 0 { msg("backtest.top_all", "All").into() } else { msg("backtest.top", "Top {}").replace("{}", &n.to_string()) } }).collect();
    let active = filter.active();
    let filters = if active > 0 { format!("{} ({active})", msg("backtest.filters", "Filters")) } else { msg("backtest.filters", "Filters").into() };
    let filters = button(container(row![glyph(&glyphs::FILTER, 13.0, p.bright), t(filters, 13.0, p.bright), glyph(&glyphs::CHEVRON, 12.0, p.bright)].spacing(6).align_y(Alignment::Center)).center_y(Length::Fill))
        .height(32)
        .padding([0, 10])
        .style(face(p, (ui.filters_open || active > 0).then_some(p.selected), p.bright, Color::TRANSPARENT, 6.0))
        .on_press(send(B::Filters(!ui.filters_open)));
    let left = row![track, t(counted, 11.5, p.text_muted)].spacing(6).align_y(Alignment::Center);
    let right = row![
        select(app, "rank".into(), ranks, &ui.settings.rank_by, |r| send(B::Rank(r)), 156.0, 27.0, p),
        select(app, "limit".into(), limits, &filter.limit, |n| send(B::Limit(n)), 83.0, 27.0, p),
        filters,
    ]
    .spacing(6)
    .align_y(Alignment::Center);
    let side = if ui.full { 20.0 } else { 14.0 };
    let bar: El<'a> = if ui.full {
        row![left, Space::new().width(Length::Fill), right].align_y(Alignment::Center).into()
    } else {
        column![left, right].spacing(8).into()
    };
    let mut page = column![line(p), container(bar).padding([12.0, side]), line(p)];

    if ui.filters_open {
        let group = |label: &'static str, all: bool, items: Vec<(String, bool, String)>, pick: fn(Option<String>) -> B| {
            let mut r = row![t(label, 12.0, p.text_muted), chip(msg("backtest.top_all", "All"), all, send(pick(None)), p)].spacing(6).align_y(Alignment::Center);
            for (label, on, value) in items {
                r = r.push(chip(label, on, send(pick(Some(value))), p));
            }
            r.wrap().vertical_spacing(4)
        };
        let symbols = result.symbols.iter().map(|s| (display_symbol(s).to_string(), filter.symbols.contains(s), s.clone())).collect();
        let tfs = result.timeframes.iter().map(|x| (tf_label(x), filter.timeframes.contains(x), x.clone())).collect();
        let number = |label: &'static str, key: &'static str, value: Option<String>| -> El<'a> {
            row![t(label, 12.0, p.text_muted), typed(app, Field::Filter(key), value.unwrap_or_default(), "", 70.0, 5.0, p)].spacing(5).align_y(Alignment::Center).into()
        };
        let numbers = row![
            number(msg("backtest.f.min_trades", "Trades ≥"), "minTrades", filter.min_trades.map(|v| v.to_string())),
            number(msg("backtest.f.max_trades", "Trades ≤"), "maxTrades", filter.max_trades.map(|v| v.to_string())),
            number(msg("backtest.f.pf", "PF ≥"), "minPf", filter.min_profit_factor.map(|v| v.to_string())),
            number(msg("backtest.f.win", "Win% ≥"), "minWin", filter.min_win_rate_pct.map(|v| v.to_string())),
            number(msg("backtest.f.dd", "Max DD ≤"), "maxDd", filter.max_drawdown.map(|v| v.to_string())),
            controls::checkbox(filter.profitable_only, msg("backtest.f.profitable", "Profitable only"), Some(send(B::ProfitableOnly(!filter.profitable_only))), p),
            link(msg("backtest.f.reset", "Reset"), send(B::ResetFilters), p),
        ]
        .spacing(12)
        .align_y(Alignment::Center);
        page = page.push(container(card(
            column![
                group(msg("backtest.f.symbol", "Symbol"), filter.symbols.is_empty(), symbols, B::FilterSymbol),
                group("TF", filter.timeframes.is_empty(), tfs, B::FilterTimeframe),
                numbers.wrap().vertical_spacing(6),
            ]
            .spacing(8),
            p,
        )).padding([8.0, side]));
    }

    let table: El<'a> = if ui.sweep_view == SweepView::Matrix { container(matrix(app, p)).padding([12.0, side]).into() } else { table(app, rows, p) };
    // Covering, the columns share the width; docked, they keep theirs and scroll.
    let table: El<'a> = if ui.full {
        table
    } else {
        scrollable(table).direction(scrollable::Direction::Horizontal(scrollable::Scrollbar::new().width(4).scroller_width(4))).width(Length::Fill).style(controls::scroll_style(p)).into()
    };
    let page = page.push(table);
    let oos = self::views(ui).and_then(|v| v.oos.as_ref()).zip(views_state(app));
    column![oos.map(|(o, state)| state.oos(o, width - 2.0, p).map(result_input)), page].into()
}

fn table<'a>(app: &'a App, rows: Vec<MarketRun>, p: ChartPalette) -> El<'a> {
    let ui = &app.backtest;
    let Some(result) = ui.result() else { return Space::new().into() };
    let split = result.split.is_some();
    let capital = result.props.capital;
    let full = ui.full;
    let inputs: Vec<&str> = result.axes.iter().map(|a| a.key()).collect();
    // Label, width covering, width docked, left aligned.
    let mut columns: Vec<(String, f32, f32, bool)> = vec![
        ("#".into(), 56.0, 32.0, true),
        (msg("backtest.f.symbol", "Symbol").into(), 116.0, 67.0, true),
        ("TF".into(), 72.0, 42.0, false),
    ];
    let share = 233.0 / inputs.len().max(1) as f32;
    columns.extend(inputs.iter().map(|k| (title_of(&result.schema, k).to_string(), share, 69.0, false)));
    if split {
        columns.extend([
            ("IS".into(), 97.0, 56.0, false),
            ("OOS".into(), 97.0, 56.0, false),
            (msg("backtest.col.pf_split", "PF IS → OOS").into(), 154.0, 89.0, false),
            (msg("backtest.col.keeps", "Keeps").into(), 91.0, 53.0, false),
            (msg("backtest.fig.dd", "Max DD").into(), 99.0, 57.0, false),
            (msg("backtest.fig.trades", "Trades").into(), 90.0, 52.0, false),
            (msg("backtest.col.check", "Check").into(), 189.0, 140.0, true),
        ]);
    } else {
        columns.extend([
            (msg("backtest.rank.net", "Net P&L").into(), 180.0, 90.0, false),
            (msg("backtest.fig.pf", "PF").into(), 140.0, 52.0, false),
            (msg("backtest.rank.win", "Win rate").into(), 160.0, 70.0, false),
            (msg("backtest.fig.dd", "Max DD").into(), 160.0, 90.0, false),
            (msg("backtest.fig.trades", "Trades").into(), 140.0, 56.0, false),
        ]);
    }
    let width = |wide: f32, narrow: f32| if full { Length::FillPortion(wide as u16) } else { Length::Fixed(narrow) };
    let cell = |content: El<'a>, i: usize, height: f32| -> El<'a> {
        let (_, wide, narrow, left) = &columns[i];
        let edge = if *left { Alignment::Start } else { Alignment::End };
        container(content).width(width(*wide, *narrow)).padding([0, 8]).align_x(edge).center_y(height).into()
    };
    let label = |s: String, color: Color| -> El<'a> { t(s, 12.5, color).into() };
    let rule = |alpha: f32| -> El<'a> { filled(Space::new().width(if full { Length::Fill } else { Length::Fixed(columns.iter().map(|c| c.2).sum::<f32>() + 40.0) }).height(1), Color { a: alpha, ..p.text_muted }, 0.0).into() };
    let side = if full { 20.0 } else { 14.0 };

    let lead: f32 = columns[..3].iter().map(|c| if full { c.1 } else { c.2 }).sum();
    let swept: f32 = columns[3..3 + inputs.len()].iter().map(|c| if full { c.1 } else { c.2 }).sum();
    let rest: f32 = columns[3 + inputs.len()..].iter().map(|c| if full { c.1 } else { c.2 }).sum::<f32>() + if full { 60.0 } else { 40.0 };
    let group = |label: String, w: f32| container(t(label, 11.0, p.text_muted).font(semibold())).width(width(w, w)).padding([0, 8]);
    let ranked = if split { msg("backtest.group.ranked_is", "Result · ranked on in sample") } else { msg("backtest.group.result", "Result") };
    let groups = row![group(String::new(), lead), group(msg("backtest.inputs", "Inputs").into(), swept), group(ranked.into(), rest)];
    let mut head = Row::new();
    for (i, c) in columns.iter().enumerate() {
        head = head.push(cell(t(c.0.clone(), 11.0, p.text_muted).font(controls::medium()).wrapping(iced::widget::text::Wrapping::None).into(), i, 29.0));
    }
    let head = head.push(Space::new().width(width(60.0, 40.0)));
    let mut list = column![container(groups).padding(Padding { top: 15.0, bottom: 2.0, ..Padding::ZERO }), head, rule(0.4)];
    if rows.is_empty() {
        return container(list.push(container(t(msg("backtest.no_match", "No runs match the current filters."), 12.0, p.text_muted)).padding(16))).padding([0.0, side]).into();
    }
    let pf = |v: Option<f64>| label(fmt::ratio(v), v.map_or(p.text_muted, |v| if v >= 1.0 { p.up_text } else { p.down_text }));
    let badge = |name: String, ink: Color| -> El<'a> { filled(t(name, 11.0, ink).font(semibold()), Color { a: 0.15, ..ink }, 4.0).padding([1, 8]).into() };
    for (i, run) in rows.into_iter().enumerate() {
        let f = run.figures.clone();
        let key = run.key();
        let mut cells: Vec<El<'a>> = vec![
            label((i + 1).to_string(), p.text_muted),
            strong(display_symbol(&run.symbol).to_string(), 12.5, p.bright).into(),
            filled(t(tf_label(&run.timeframe), 11.0, p.bright).font(controls::medium()), Color { a: 0.06, ..p.bright }, 5.0).padding([0, 6]).into(),
        ];
        cells.extend(inputs.iter().map(|k| label(run.inputs.get(*k).map(value_text).unwrap_or_default(), p.bright)));
        match &f.split {
            Some(s) if split => {
                let check = ui.check(result, &run);
                let keep = check.as_ref().and_then(|c| c.keep);
                let pct = |v: f64| label(signed_pct(v / capital * 100.0, 1), tone(v, p));
                let verdict: El<'a> = match &check {
                    Some(c) => {
                        let (name, ink) = match c.cut {
                            None => (msg("backtest.holds", "Holds up").to_string(), p.up_text),
                            Some(cut) => (cut_label(cut, &ui.settings.rules), if cut == zentra_algo::oos::Cut::OosLoss { p.down_text } else { p.warning }),
                        };
                        let mut v = row![badge(name, ink)].spacing(4);
                        if c.peak {
                            v = v.push(badge(format!("⚠ {}", msg("backtest.cut.peak", "Lone peak")), p.warning));
                        }
                        v.into()
                    }
                    None => label("—".into(), p.text_muted),
                };
                cells.extend([
                    pct(s.is.net),
                    pct(s.oos.net),
                    row![pf(s.is.profit_factor), label("→".into(), p.text_muted), pf(s.oos.profit_factor)].spacing(4).into(),
                    label(keep.map_or_else(|| "—".into(), |k| format!("{}%", (k * 100.0).round())), match keep {
                        None => p.text_muted,
                        Some(k) if k >= ui.settings.rules.min_keep => p.bright,
                        Some(_) => p.down_text,
                    }),
                    label(format!("{:.1}%", f.max_drawdown / capital * 100.0), p.bright),
                    label(f.trades.to_string(), p.bright),
                    verdict,
                ]);
            }
            _ => cells.extend([
                label(fmt::signed(f.net), tone(f.net, p)),
                pf(f.profit_factor),
                label(fmt::pct(f.win_rate), p.bright),
                if f.max_drawdown > 0.0 { label(format!("−{}", fmt::money(f.max_drawdown)), p.down_text) } else { label(fmt::money(0.0), p.bright) },
                label(f.trades.to_string(), p.bright),
            ]),
        }
        let mut r = Row::new();
        for (i, content) in cells.into_iter().enumerate() {
            r = r.push(cell(content, i, 32.5));
        }
        let selected = ui.active.as_deref() == Some(key.as_str());
        let total: f32 = columns.iter().map(|c| if full { c.1 } else { c.2 }).sum();
        let open = button(r).width(width(total, total)).padding(0).style(face(p, None, p.text, Color::TRANSPARENT, 0.0)).on_press(send(B::Select(key.clone())));
        let star = button(t("☆", 13.0, p.text_muted)).padding([0, 4]).style(face(p, None, p.text_muted, Color::TRANSPARENT, 4.0)).on_press(send(B::SaveAs(result.id.clone(), Some(key))));
        let star = container(star).width(width(60.0, 40.0)).align_x(Alignment::Center);
        let line_of = container(row![open, star].align_y(Alignment::Center));
        let line_of = line_of.style(move |_| container::Style { background: selected.then(|| p.selected.into()), ..Default::default() });
        list = list.push(line_of).push(rule(0.08));
    }
    container(list).padding([0.0, side]).into()
}

fn matrix<'a>(app: &'a App, p: ChartPalette) -> El<'a> {
    let ui = &app.backtest;
    let Some(result) = ui.result() else { return Space::new().into() };
    let filter = ui.filter();
    let (matched, _) = zentra_algo::sweep_filter::filter_and_rank(&result.runs, &filter);
    let symbols: Vec<&str> = if filter.symbols.is_empty() { result.symbols.iter() } else { filter.symbols.iter() }.map(String::as_str).collect();
    let tfs: Vec<&str> = if filter.timeframes.is_empty() { result.timeframes.iter() } else { filter.timeframes.iter() }.map(String::as_str).collect();
    let cells = zentra_algo::sweep_filter::symbol_timeframe_matrix(&matched, &symbols, &tfs);
    let top = cells.values().map(|c| c.figures.net).fold(0.0, f64::max);
    let mut head = row![t(msg("backtest.f.symbol", "Symbol"), 11.0, p.text_muted).width(80)].spacing(6);
    for tf in &tfs {
        head = head.push(t(tf_label(tf), 11.0, p.text_muted).width(120));
    }
    let mut list = column![head].spacing(6);
    for symbol in &symbols {
        let mut r = row![strong(display_symbol(symbol).to_string(), 12.0, p.bright).width(80)].spacing(6).align_y(Alignment::Center);
        for tf in &tfs {
            let Some(best) = cells.get(&(symbol.to_uppercase(), tf.to_string())) else {
                r = r.push(t("—", 12.0, p.text_muted).width(120));
                continue;
            };
            let f = &best.figures;
            let tone = if f.net >= 0.0 { p.up_text } else { p.down_text };
            let strength = if f.net > 0.0 && top > 0.0 { 0.08 + (f.net / top) as f32 * 0.47 } else { 0.08 };
            let key = best.key();
            let selected = ui.active.as_deref() == Some(key.as_str());
            let sub = format!("PF {} · {}T", fmt::ratio(f.profit_factor), f.trades);
            r = r.push(
                button(column![strong(fmt::signed(f.net), 12.0, tone), t(sub, 11.0, p.text_muted)])
                    .width(120)
                    .padding(8)
                    .style(face(p, Some(Color { a: strength * 0.5, ..tone }), p.text, if selected { p.bright } else { p.border }, 4.0))
                    .on_press(send(B::Select(key))),
            );
        }
        list = list.push(r);
    }
    list.into()
}

/// The Setup dialog, or the preset being named over it.
pub fn dialog<'a>(app: &'a App, window: &str, p: ChartPalette) -> Option<El<'a>> {
    let ui = &app.backtest;
    let size = app.window_size(window);
    // A tenth down the window, as far as it fits.
    let at = |w: f32, h: f32| Point::new(((size.width - w) / 2.0).max(0.0).round(), (size.height * 0.1).min(size.height - h).max(0.0).round());
    let dimmed = |dialog: El<'a>| -> El<'a> {
        let shade = filled(Space::new().width(Length::Fill).height(Length::Fill), Color { a: 0.45, ..Color::BLACK }, 0.0);
        iced::widget::stack![shade, dialog].width(Length::Fill).height(Length::Fill).into()
    };
    if let Some(form) = &ui.save_preset {
        let body = column![
            t(msg("backtest.preset.name", "Name"), 12.0, p.text_muted),
            controls::field("", &form.name, |s| send(B::PresetName(s)), p).on_submit(send(B::PresetSave)),
            row![Space::new().width(Length::Fill), quiet(msg("backtest.cancel", "Cancel"), send(B::PresetCancel), p), controls::outline_button(msg("backtest.save", "Save"), Some(send(B::PresetSave)), p)].spacing(8),
        ]
        .spacing(10)
        .padding(16);
        let name = app.scripts.get(&form.strategy).map(|s| s.name.clone()).unwrap_or_default();
        let title = format!("{} · {name}", msg("backtest.preset.title", "Save preset"));
        return Some(dimmed(controls::dialog(title, "", body, (440.0, None), at(440.0, 220.0), send(B::PresetCancel), Message::CloseMenu, p)));
    }
    let setup = ui.setup.as_ref()?;
    let close = send(B::CloseSetup(false, false));
    let ids = app.backtest_picked();
    let symbols = app.backtest_symbols();
    let timeframes = app.backtest_timeframes();
    let total = app.backtest_total();
    let props = zentra_algo::properties::strategy_props(&ui.settings.props, 0.1);
    let swept = ids.iter().filter(|id| app.backtest_combos(id) > 1.0).count();
    let share = (ui.settings.oos_pct * 100.0).round();
    let range = if ui.settings.preset == "custom" { msg("backtest.custom", "Custom").to_string() } else { ui.settings.preset.clone() };
    let nav = [
        (Section::Strategies, msg("backtest.sec.strategies", "Strategies & inputs"), msg("backtest.n_picked", "{} picked").replace("{}", &ids.len().to_string())),
        (Section::Markets, msg("backtest.sec.markets", "Markets & dates"), format!("{} · {} TF · {range}", count(symbols.len(), msg("backtest.symbol_one", "{} symbol"), msg("backtest.n_symbols", "{} symbols")), timeframes.len())),
        (Section::Props, msg("backtest.properties", "Properties"), format!("{} USD · 1:{}", fmt::money(props.capital), props.leverage)),
        (Section::Optimize, msg("backtest.sec.optimize", "Optimize"), if swept > 0 { msg("backtest.n_swept", "{} swept").replace("{}", &swept.to_string()) } else { msg("backtest.off", "Off").into() }),
        (Section::Oos, msg("backtest.sec.oos", "Out-of-sample"), if ui.settings.oos_on { msg("backtest.last_pct", "Last {}%").replace("{}", &share.to_string()) } else { msg("backtest.off", "Off").into() }),
    ];
    let nav = nav.into_iter().fold(Column::new().spacing(2), |nav, (section, title, meta)| {
        let on = section == setup.section;
        let title = t(title, 12.5, p.bright).line_height(1.5).font(if on { semibold() } else { controls::medium() });
        nav.push(
            button(column![title, t(meta, 11.0, p.text_muted).line_height(1.5)])
                .width(Length::Fill)
                .height(50.3)
                .padding([7, 10])
                .style(face(p, on.then_some(p.selected), p.bright, Color::TRANSPARENT, 6.0))
                .on_press(send(B::Section(section))),
        )
    });
    let page: El<'a> = match setup.section {
        Section::Strategies => strategies_page(app, p),
        Section::Markets => markets_page(app, p),
        Section::Props => props_page(app, p),
        Section::Optimize => optimize_page(app, p),
        Section::Oos => oos_page(app, p),
    };
    let body_height = 533.0;
    let middle = row![
        container(nav).width(NAV).height(body_height).padding(Padding { top: 10.0, right: 10.0, bottom: 10.0, left: 10.0 }),
        filled(Space::new().width(1).height(body_height), p.border, 0.0),
        scrollable(container(page).padding(Padding { top: 14.0, right: 16.0, bottom: 14.0, left: 15.0 })).width(Length::Fill).height(body_height).direction(controls::scrollbar()).style(controls::scroll_style(p)),
    ];
    let summary = [
        count(ids.len(), msg("backtest.strategy_one", "{} strategy"), msg("backtest.n_strategies", "{} strategies")),
        count(symbols.len() * timeframes.len(), msg("backtest.market_one", "{} market"), msg("backtest.n_markets", "{} markets")),
        count(total as usize, msg("backtest.run_one", "{} run"), msg("backtest.n_runs", "{} runs")),
    ]
    .join(" · ");
    let ready = !ids.is_empty() && ui.running.is_none();
    let cancel = action_button(msg("backtest.cancel", "Cancel"), Some(send(B::CloseSetup(false, false))), None, p.text_muted, Color::TRANSPARENT, p);
    let save = action_button(msg("backtest.save", "Save"), Some(send(B::CloseSetup(true, false))), None, p.bright, p.border, p);
    let ink = if ready { p.accent_text } else { p.accent_text.scale_alpha(0.5) };
    let run = action_button(format!("▷ {}", msg("backtest.save_run", "Save & run")), ready.then(|| send(B::CloseSetup(true, true))), Some(p.selected), ink, p.selected, p);
    let foot = row![t(summary, 12.0, if total > crate::state::backtest_app::WARN_RUNS as f64 { p.warning } else { p.text_muted }).width(Length::Fill), cancel, save, run]
        .spacing(8)
        .align_y(Alignment::Center)
        .padding(Padding { top: 0.0, right: 16.0, bottom: 16.0, left: 16.0 });
    let body = column![middle, foot];
    let title = msg("backtest.setup", "Backtest setup").to_string();
    Some(dimmed(controls::dialog(title, "", body, (DIALOG.0, Some(DIALOG.1)), at(DIALOG.0, DIALOG.1), close, Message::CloseMenu, p)))
}

/// A property's title in the current language; a script's own titles are its author's.
fn shown_title(spec: &InputSpec, props: bool) -> Cow<'_, str> {
    // The second half of a property pair has no title of its own.
    let own = if spec.title.is_empty() && !props { Cow::Borrowed(spec.key.as_str()) } else { Cow::Borrowed(spec.title.as_str()) };
    if !props {
        return own;
    }
    translated(&format!("backtest.prop.{}", spec.key)).map_or(own, Cow::Borrowed)
}

/// Rows of label and control for `schema`; `scope` is the strategy, or `None` for the properties.
fn form<'a>(app: &'a App, scope: Option<&str>, schema: &[InputSpec], values: &serde_json::Map<String, Value>, p: ChartPalette) -> Column<'a, Message> {
    let mut list = Column::new().spacing(6);
    let mut group: Option<&str> = None;
    let props = scope.is_none();
    for spec in schema {
        if spec.kind == InputType::Color {
            continue;
        }
        let value = values.get(&spec.key).unwrap_or(&spec.defval).clone();
        if spec.group.is_some() && spec.group.as_deref() != group {
            let name = spec.group.clone().unwrap_or_default();
            let name = translated(&format!("backtest.group.{name}")).filter(|_| props).map_or(name, str::to_string);
            list = list.push(container(t(name, 11.0, p.text_muted)).padding(Padding { top: 4.0, bottom: 2.0, ..Padding::ZERO }));
        }
        group = spec.group.as_deref();
        let owner = scope.map(str::to_string);
        let key = spec.key.clone();
        let field = match scope {
            Some(id) => Field::Input(id.into(), spec.key.clone()),
            None => Field::Prop(spec.key.clone()),
        };
        let control: El<'a> = if spec.kind == InputType::Bool {
            let on = value == true;
            controls::small_switch(on, Some(send(B::Value(owner, key, (!on).into()))), p)
        } else if let Some(options) = spec.options.as_ref().filter(|o| !o.is_empty()) {
            let options = options.iter().map(|o| Opt { value: o.clone(), label: translated(&format!("backtest.option.{o}")).filter(|_| props).map_or_else(|| o.clone(), str::to_string) }).collect();
            let chosen = value.as_str().unwrap_or_default().to_string();
            let id = format!("value:{}:{key}", scope.unwrap_or_default());
            select(app, id, options, &chosen, move |v| send(B::Value(owner.clone(), key.clone(), v.into())), 170.0, 28.0, p)
        } else {
            typed(app, field, value_text(&value), "", 170.0, 7.9, p)
        };
        let mut name = shown_title(spec, props).into_owned();
        // The second half of a pair sits under the first without a title.
        if props && spec.key == "commission_type" {
            name.clear();
        }
        list = list.push(row![t(name, 12.5, p.text).width(Length::Fill), container(control).width(170)].spacing(10).align_y(Alignment::Center));
    }
    list
}

/// The 13 by 13 tick of the strategy rows.
fn tick<'a>(on: bool, press: Option<Message>, p: ChartPalette) -> El<'a> {
    let box_ = container(glyph(&glyphs::CHECK, 9.0, if on { p.bg } else { Color::TRANSPARENT }))
        .center_x(13)
        .center_y(13)
        .style(move |_| container::Style { background: on.then(|| p.bright.into()), border: iced::Border { color: if on { p.bright } else { p.strong }, width: 1.0, radius: 3.0.into() }, ..Default::default() });
    button(box_).padding(0).style(face(p, None, p.text, Color::TRANSPARENT, 3.0)).on_press_maybe(press).into()
}

/// The head of a card: its name, and something at the right.
fn card_head<'a>(title: impl text::IntoFragment<'a>, right: impl Into<El<'a>>, p: ChartPalette) -> El<'a> {
    row![strong(title, 11.0, p.text_muted).width(Length::Fill), right.into()].height(14.3).align_y(Alignment::Center).into()
}

fn strategies_page<'a>(app: &'a App, p: ChartPalette) -> El<'a> {
    let ui = &app.backtest;
    let ids = app.backtest_picked();
    let picked = msg("backtest.picked_of", "{} of {} picked").replacen("{}", &ids.len().to_string(), 1).replacen("{}", &MAX_COMPARED.to_string(), 1);
    let head = card_head(msg("backtest.strategies", "Strategies"), t(picked, 11.5, p.text_muted), p);
    let mut list = column![head, Space::new().height(13)].spacing(0);
    for script in app.backtest_strategies() {
        let id = script.id.clone();
        let on = ids.contains(&id);
        let open = ui.expanded.as_deref() == Some(id.as_str());
        let can = on || ids.len() < MAX_COMPARED;
        let check = tick(on, can.then(|| send(B::Pick(id.clone(), !on))), p);
        let color = if on { slot_color(ui.settings.slots.get(&id).copied().unwrap_or(0), p) } else { Color::TRANSPARENT };
        let name = button(strong(script.name.clone(), 12.5, p.bright)).padding(0).width(Length::Fill).style(face(p, None, p.bright, Color::TRANSPARENT, 4.0)).on_press(send(B::Expand(id.clone())));
        let saved = app.backtest_presets(&id);
        let inputs = ui.settings.inputs_of(&id);
        let current = saved.iter().find(|x| x.inputs == inputs).map(|x| x.id.clone()).unwrap_or_default();
        let none = if saved.is_empty() { msg("backtest.no_presets", "No presets") } else { msg("backtest.custom_inputs", "Custom inputs") };
        let options = std::iter::once(Opt { value: String::new(), label: none.into() }).chain(saved.iter().map(|x| Opt { value: x.id.clone(), label: x.name.clone() })).collect();
        let strategy = id.clone();
        let preset = select(app, format!("preset:{id}"), options, &current, move |v| send(B::ApplyPreset(strategy.clone(), v)), 160.0, 27.0, p);
        let schema = ui.schemas.get(&script.source);
        let changed = match schema {
            Some(s) => s.iter().filter(|i| inputs.get(&i.key).is_some_and(|v| *v != i.defval)).count(),
            None => inputs.len(),
        };
        let note = if changed > 0 { msg("backtest.n_changed", "{} changed").replace("{}", &changed.to_string()) } else { msg("backtest.default", "default").into() };
        let label = row![t(msg("backtest.inputs", "Inputs"), 13.0, p.text), t(note, 11.0, p.text_muted), t(if open { "▴" } else { "▾" }, 11.0, p.text_muted)].spacing(5).align_y(Alignment::Center);
        let toggle = button(container(label).center_y(Length::Fill).center_x(Length::Fill))
            .width(124)
            .height(32)
            .padding(0)
            .style(face(p, open.then_some(p.selected), p.text, p.border, 6.0))
            .on_press(send(B::Expand(id.clone())));
        list = list.push(row![check, Space::new().width(8), dot(color), Space::new().width(8), name, preset, Space::new().width(8), toggle, Space::new().width(6)].height(32).align_y(Alignment::Center));
        if !open {
            continue;
        }
        let fields: El<'a> = match schema {
            Some(s) if s.is_empty() => t(msg("backtest.no_inputs", "This strategy has no inputs."), 12.0, p.text_muted).into(),
            Some(s) => form(app, Some(&id), s, &inputs, p).into(),
            None => t(msg("backtest.reading", "Reading its inputs…"), 12.0, p.text_muted).into(),
        };
        let mut links = row![link(msg("backtest.save_as", "Save as preset…"), send(B::SaveAs(id.clone(), None)), p)].spacing(14);
        let listed = ui.preset_list.as_deref() == Some(id.as_str());
        if !saved.is_empty() {
            links = links.push(link(msg("backtest.presets", "Presets…"), send(B::Presets((!listed).then(|| id.clone()))), p));
        }
        links = links.push(quiet(msg("backtest.reset_inputs", "Reset to script defaults"), send(B::ResetInputs(id.clone())), p));
        let mut block = column![fields, links.height(15)].spacing(8);
        if listed {
            for preset in &saved {
                block = block.push(
                    row![
                        column![strong(preset.name.clone(), 12.0, p.bright), t(preset_line(preset.score.as_ref()), 11.0, p.text_muted)].width(Length::Fill),
                        link(msg("backtest.apply", "Apply"), send(B::ApplyPreset(id.clone(), preset.id.clone())), p),
                        quiet("✕", send(B::DeletePreset(id.clone(), preset.id.clone())), p),
                    ]
                    .spacing(10)
                    .align_y(Alignment::Center),
                );
            }
        }
        list = list.push(container(block).padding(Padding { left: 32.0, right: 6.0, top: 8.0, bottom: 19.0 }));
    }
    if app.backtest_strategies().is_empty() {
        list = list.push(t(msg("backtest.empty.none", "Create a strategy in the Script panel first."), 11.5, p.text_muted));
    }
    list = list.push(container(t(msg("backtest.strategies.note", "Each strategy keeps its own inputs. The account and costs on Properties apply to all of them."), 11.5, p.text_muted)).padding(Padding { top: 11.0, ..Padding::ZERO }));
    card(list, p)
}

fn preset_line(score: Option<&Value>) -> String {
    let Some(s) = score else { return msg("backtest.preset.inputs", "Saved inputs").into() };
    let pct = |key: &str| s[key].as_f64().map(|v| signed_pct(v, 1));
    let mut line = format!("{} {} · {}", display_symbol(s["symbol"].as_str().unwrap_or_default()), tf_label(s["timeframe"].as_str().unwrap_or_default()), pct("netPct").unwrap_or_default());
    if let (Some(is), Some(oos)) = (pct("isPct"), pct("oosPct")) {
        line += &format!(" · IS {is} → OOS {oos}");
    }
    match s["holds"].as_bool() {
        Some(true) => line += &format!(" · {}", msg("backtest.holds", "Holds up")),
        Some(false) => line += &format!(" · {}", msg("backtest.not_holds", "Did not hold up")),
        None => {}
    }
    line
}

fn markets_page<'a>(app: &'a App, p: ChartPalette) -> El<'a> {
    let ui = &app.backtest;
    let Some(setup) = &ui.setup else { return Space::new().into() };
    let saved = &ui.settings;
    let chart_symbol = app.engine.symbol.ticker.clone();
    let symbols_text = match saved.symbols.as_slice() {
        [] => msg("backtest.chart_of", "Chart ({})").replace("{}", &chart_symbol),
        list if list.len() <= 2 => list.iter().map(|s| display_symbol(s)).collect::<Vec<_>>().join(", "),
        list => msg("backtest.n_symbols", "{} symbols").replace("{}", &list.len().to_string()),
    };
    let tfs_text = match saved.timeframes.as_slice() {
        [] => msg("backtest.chart_of", "Chart ({})").replace("{}", &tf_label(&app.engine.timeframe)),
        list if list.len() <= 2 => list.iter().map(|s| tf_label(s)).collect::<Vec<_>>().join(", "),
        list => msg("backtest.n_timeframes", "{} timeframes").replace("{}", &list.len().to_string()),
    };
    let toggle = |picker: Picker| send(B::Picker((setup.picker != Some(picker)).then_some(picker)));
    let face_of = |label: &str, width: f32, picker: Picker| controls::sized_select(label, width, 30.0, 12.0, setup.picker == Some(picker), toggle(picker), p);
    let mut markets = column![
        card_head(msg("backtest.markets", "Markets"), Space::new(), p),
        row![face_of(&symbols_text, 551.3, Picker::Symbols), face_of(&tfs_text, 92.7, Picker::Timeframes)].spacing(6),
    ]
    .spacing(8);
    match setup.picker {
        Some(Picker::Symbols) => {
            let mut all: Vec<(String, String)> = Vec::new();
            let listed = app.feed_symbols.iter().map(|s| (s.name.clone(), s.description.clone().unwrap_or_default()));
            let demo = crate::demo_data::DEMO_SYMBOLS.iter().filter(|_| app.feed_symbols.is_empty()).map(|s| (s.ticker.to_string(), s.description.to_string()));
            for (name, about) in saved.symbols.iter().map(|s| (s.clone(), String::new())).chain(std::iter::once((chart_symbol.clone(), msg("backtest.current_chart", "Current chart").into()))).chain(listed).chain(demo) {
                if !all.iter().any(|a| display_symbol(&a.0).eq_ignore_ascii_case(display_symbol(&name))) {
                    all.push((name, about));
                }
            }
            let query = setup.search.trim().to_lowercase();
            all.retain(|(n, d)| query.is_empty() || n.to_lowercase().contains(&query) || d.to_lowercase().contains(&query));
            // Enter takes the first match, else the name as typed.
            let enter = (!query.is_empty()).then(|| send(B::Symbol(Some(all.first().map_or_else(|| setup.search.trim().to_uppercase(), |a| a.0.clone())))));
            let search = text_input(msg("backtest.search_symbols", "Search symbols…"), &setup.search).on_input(|s| send(B::Search(s))).on_submit_maybe(enter).size(13).padding(7);
            markets = markets.push(row![search, link(msg("backtest.use_chart", "Use chart"), send(B::Symbol(None)), p)].spacing(10).align_y(Alignment::Center));
            let list = all.into_iter().take(80).fold(Column::new(), |list, (name, about)| {
                let on = saved.symbols.iter().any(|s| display_symbol(s).eq_ignore_ascii_case(display_symbol(&name)));
                let line = row![t(if on { "✓" } else { "" }, 12.0, p.bright).width(16), strong(display_symbol(&name).to_string(), 12.0, p.bright).width(110), t(about, 12.0, p.text_muted)].spacing(6);
                list.push(button(line).width(Length::Fill).padding([5, 8]).style(face(p, on.then_some(p.selected), p.text, Color::TRANSPARENT, 4.0)).on_press(send(B::Symbol(Some(name)))))
            });
            markets = markets.push(scrollable(list).height(220).direction(controls::scrollbar()).style(controls::scroll_style(p)));
        }
        Some(Picker::Timeframes) => {
            let mut all: Vec<String> = TIMEFRAMES.iter().map(|s| s.to_string()).chain(saved.timeframes.iter().cloned()).chain([app.engine.timeframe.clone()]).collect();
            all.sort_by_key(|x| (zentra_core::timeframe_to_ms(x), x.clone()));
            all.dedup();
            let grid = all.into_iter().fold(Row::new().spacing(6), |r, tf| r.push(chip(tf_label(&tf), saved.timeframes.contains(&tf), send(B::Timeframe(Some(tf.clone()))), p)));
            markets = markets.push(grid.wrap().vertical_spacing(6)).push(link(msg("backtest.use_chart", "Use chart"), send(B::Timeframe(None)), p));
        }
        None => {}
    }

    let (from, to) = app.backtest_range();
    let zone = app.journal_zone();
    let days = ((to - from) as f64 / 86_400_000.0).round().max(1.0) as usize;
    let presets = PRESETS.iter().fold(Row::new().spacing(6), |r, &(name, _)| {
        let label = if name == "custom" { msg("backtest.custom", "Custom") } else { name };
        r.push(chip(label, saved.preset == name, send(B::Range(name)), p))
    });
    let date = |field: Field, label: &'static str, t_ms: i64, width: f32| -> El<'a> {
        row![t(label, 12.0, p.text_muted).width(26), typed(app, field, iso_day(t_ms, zone), "YYYY-MM-DD", width, 6.0, p)].spacing(6).align_y(Alignment::Center).into()
    };
    let range = column![
        card_head(msg("backtest.date_range", "Date Range"), t(count(days, msg("backtest.day_one", "{} day"), msg("backtest.n_days", "{} days")), 11.5, p.text_muted), p),
        presets.spacing(4),
        row![date(Field::From, msg("backtest.from", "From"), from, 289.4), date(Field::To, msg("backtest.to", "To"), to, 303.6)].spacing(8),
    ]
    .spacing(8);
    column![card(markets, p), card(range, p)].spacing(10).into()
}

fn props_page<'a>(app: &'a App, p: ChartPalette) -> El<'a> {
    let saved = &app.backtest.settings.props;
    let own = !saved.contains_key("order_size") && !saved.contains_key("order_size_type");
    let schema: Vec<InputSpec> = strategy_prop_schema(0.1).into_iter().filter(|s| !own || (s.key != "order_size" && s.key != "order_size_type")).collect();
    let same = row![t(msg("backtest.same_for_all", "Same for every strategy in the run"), 11.5, p.text_muted), Space::new().width(184)];
    let head = card_head(msg("backtest.account_costs", "Account and costs"), same, p);
    let own_size = row![
        t(msg("backtest.own_size", "Order size from each script"), 12.5, p.text).width(Length::Fill),
        container(controls::small_switch(own, Some(send(B::OwnSize(!own))), p)).width(170),
    ]
    .spacing(10)
    .padding(Padding { left: 0.0, right: 0.0, top: 0.0, bottom: 0.0 })
    .align_y(Alignment::Center);
    let note = t(
        msg("backtest.own_size.note", "With order size from each script on, each strategy trades the size its strategy() call gives. Turn it off to give every strategy the same size."),
        11.5,
        p.text_muted,
    );
    let body = column![head, own_size, form(app, None, &schema, saved, p), note].spacing(8);
    card(body, p)
}

fn optimize_page<'a>(app: &'a App, p: ChartPalette) -> El<'a> {
    let ui = &app.backtest;
    let ids = app.backtest_picked();
    let Some(id) = ui.settings.strategy.clone().filter(|id| ids.contains(id)).or_else(|| ids.first().cloned()) else {
        return t(msg("backtest.pick", "Pick a strategy"), 12.0, p.text_muted).into();
    };
    let mut page = Column::new().spacing(10);
    if ids.len() > 1 {
        let chips = ids.iter().fold(Row::new().spacing(6), |r, x| {
            let combos = app.backtest_combos(x);
            let state = if !ui.settings.sweep_on(x) {
                msg("backtest.off", "Off").to_string()
            } else if combos > 1.0 {
                msg("backtest.n_combos", "{} combinations").replace("{}", &grouped(combos))
            } else {
                msg("backtest.no_ranges", "no ranges yet").into()
            };
            let name = app.scripts.get(x).map(|s| s.name.clone()).unwrap_or_default();
            let inside = row![dot(slot_color(ui.settings.slots.get(x).copied().unwrap_or(0), p)), t(name, 12.0, p.bright), t(state, 11.0, p.text_muted)].spacing(6).align_y(Alignment::Center);
            r.push(boxed(inside, Some(send(B::Edit(x.clone()))), *x == id, p))
        });
        page = page.push(chips.wrap().vertical_spacing(6));
    }
    let script = app.scripts.get(&id);
    let name = script.map(|s| s.name.clone()).unwrap_or_default();
    let on = ui.settings.sweep_on(&id);
    let head = row![
        strong(msg("backtest.sweep_of", "Sweep inputs of {}").replace("{}", &name), 11.0, p.text_muted).width(Length::Fill),
        controls::small_switch(on, Some(send(B::SweepOn(id.clone(), !on))), p),
    ]
    .align_y(Alignment::Center);
    let mut body = column![head].spacing(4);
    let schema = script.and_then(|s| ui.schemas.get(&s.source));
    if on {
        let items: Vec<&InputSpec> = schema.map(|s| s.iter().filter(|i| sweepable(i)).collect()).unwrap_or_default();
        let config = ui.settings.sweep.get(&id).cloned().unwrap_or_default();
        let inputs = ui.settings.inputs_of(&id);
        if items.iter().any(|i| is_numeric_sweepable(i)) {
            let head = |label: &'static str| t(label, 11.0, p.text_muted).width(58);
            body = body.push(Space::new().height(4)).push(line(p)).push(
                row![t(msg("backtest.input", "Input"), 11.0, p.text_muted).width(Length::Fill), head(msg("backtest.from", "From")), head(msg("backtest.to", "To")), head(msg("backtest.step", "Step"))].spacing(6).padding([3, 0]),
            );
        }
        for spec in &items {
            let title = t(shown_title(spec, false).into_owned(), 12.0, p.text).width(Length::Fill);
            if is_numeric_sweepable(spec) {
                let fixed = value_text(inputs.get(&spec.key).unwrap_or(&spec.defval));
                let cell = |end: &'static str| {
                    let saved = config["ranges"][&spec.key][end].as_f64().map(|v| v.to_string()).unwrap_or_default();
                    typed(app, Field::Range(id.clone(), spec.key.clone(), end), saved, if end == "step" { "" } else { &fixed }, 58.0, 5.2, p)
                };
                body = body.push(row![title, cell("from"), cell("to"), cell("step")].spacing(6).align_y(Alignment::Center));
            } else {
                let picked = config["choices"][&spec.key].as_array().cloned().unwrap_or_default();
                let chips = choice_options(spec).into_iter().fold(Row::new().spacing(6), |r, option| {
                    r.push(chip(value_text(&option), picked.contains(&option), send(B::Choice(id.clone(), spec.key.clone(), option.clone())), p))
                });
                body = body.push(row![title, chips.wrap()].spacing(8).align_y(Alignment::Center));
            }
        }
        let combos = app.backtest_combos(&id);
        let markets = app.backtest_symbols().len() * app.backtest_timeframes().len();
        let total = combos * markets as f64;
        if items.is_empty() {
            let text_line = if schema.is_some() { msg("backtest.no_sweepable", "No sweepable inputs.") } else { msg("backtest.reading", "Reading its inputs…") };
            body = body.push(t(text_line, 12.0, p.text_muted));
        } else if !ui.settings.axes(&id, schema.map_or(&[], |s| s)).is_empty() {
            let warn = total > crate::state::backtest_app::WARN_RUNS as f64;
            body = body.push(t(msg("backtest.n_runs", "{} runs").replace("{}", &grouped(total)), 11.0, if warn { p.warning } else { p.text_muted }));
            if combos > zentra_algo::sweep::MAX_SWEEP_COMBINATIONS as f64 {
                body = body.push(t(msg("backtest.too_many", "{} combinations; at most 100,000. Narrow the sweep.").replace("{}", &grouped(combos)), 12.0, p.down_text));
            }
        }
    }
    page.push(card(body, p)).into()
}

fn oos_page<'a>(app: &'a App, p: ChartPalette) -> El<'a> {
    let settings = &app.backtest.settings;
    let on = settings.oos_on;
    let pct = settings.oos_pct;
    let (from, to) = app.backtest_range();
    let split = split_time(from, to, pct);
    let zone = app.journal_zone();
    let day = |t_ms: i64| short_date(t_ms, zone).rsplit_once(' ').map_or_else(String::new, |x| x.0.to_string());
    let head = card_head(msg("backtest.oos_check", "Out-of-sample check"), controls::small_switch(on, Some(send(B::OosOn(!on))), p), p);
    let slider = row![
        t(msg("backtest.hold_out", "Hold out the last"), 11.5, p.text_muted),
        strong(format!("{}%", (pct * 100.0).round()), 11.5, p.bright),
        controls::slider_bar(10.0..=50.0, (pct * 100.0) as f32, |v| send(B::OosShare((v / 5.0).round() * 5.0)), p),
    ]
    .spacing(10)
    .height(19)
    .align_y(Alignment::Center);
    let part = |label: String, share: f64, fill: Color| {
        container(t(label, 11.0, p.bright).font(semibold())).padding([0, 6]).center_y(18).width(Length::FillPortion((share * 100.0).round() as u16)).style(move |_| container::Style { background: Some(fill.into()), ..Default::default() })
    };
    let bars = row![
        part(format!("{} · {} – {}", msg("backtest.in_sample", "In sample"), day(from), day(split)), 1.0 - pct, p.selected),
        part(format!("OOS · {} – {}", day(split), day(to)), pct, p.border),
    ]
    .spacing(2);
    let note = if on {
        msg("backtest.oos.note", "Sweeps rank on the in-sample part only. The held-back part scores them and the overfit rules flag what did not carry over.")
    } else {
        msg("backtest.oos.off", "Off: every run uses the whole range.")
    };
    card(column![head, slider, bars, t(note, 11.5, p.text_muted)].spacing(8), p)
}

pub fn panel_size(app: &App, window: Size, rail: f32) -> El<'_> {
    let p = app.view_state.ui;
    container(panel(app, window.width - rail, p)).height(window.height - 37.0).into()
}

#[cfg(test)]
mod tests {
    use iced::futures::StreamExt;
    use serde_json::json;

    use super::*;
    use crate::state::LaunchOptions;

    #[test]
    fn a_running_sweep_feeds_the_live_simulation() {
        let (mut app, _) = App::new_with_options(LaunchOptions { demo: true, demo_reference: true, ..Default::default() });
        app.backtest_screen("60-setup-optimize-on");
        app.backtest.settings.sweep_mut("ema")["ranges"] = json!({"fast": {"from": 2, "to": 50, "step": 1}, "slow": {"from": 5, "to": 200, "step": 1}});
        let p = app.view_state.ui;
        // Drawing the panel hands the module its way to the result views.
        let _ = panel(&app, 640.0, p);
        let mut events = app.backtest_start(None).unwrap();
        assert_eq!(app.backtest.settings.tab, Tab::Simulation);
        let mut fed = false;
        while let Some(event) = iced::futures::executor::block_on(events.next()) {
            app.backtest_event(event);
            fed |= views_state(&app).is_some_and(|v| v.live_frame() > 0);
        }
        assert!(fed, "no batch reached the simulation");
        assert!(app.backtest.ticking.is_none(), "nothing moves once the sweep is over");
        assert_eq!(views_state(&app).unwrap().live_frame(), 0);
    }

    #[test]
    fn a_job_thread_that_dies_ends_the_run_with_an_error() {
        let (mut app, _) = App::new_with_options(LaunchOptions { demo: true, demo_reference: true, ..Default::default() });
        app.backtest_screen("60-setup-optimize-on");
        drop(app.backtest_start(None).unwrap());
        let number = app.backtest.number;
        // What a panic leaves behind: the sender dropped, nothing sent.
        let (tx, rx) = iced::futures::channel::mpsc::unbounded();
        drop(tx);
        let mut events = Box::pin(crate::state::backtest_app::job_events(number, rx));
        while let Some(event) = iced::futures::executor::block_on(events.next()) {
            app.backtest_event(event);
        }
        assert!(app.backtest.running.is_none());
        assert_eq!(app.backtest_status().kind, Kind::Error);
    }
}

