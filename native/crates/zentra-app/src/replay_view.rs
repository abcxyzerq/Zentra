//! The replay bar under the order bar.

use iced::widget::{Row, Space, column, container, opaque, responsive, row, slider, stack, text, tooltip};
use iced::{Alignment, Color, Element, Length, Padding, Point};
use zentra_chart::{ChartPalette, with_alpha};
use zentra_workspace::app::Tab;
use zentra_workspace::replay::{GoTo, INTERVALS, SPEEDS, interval_enabled};
use zentra_workspace::time::Session;

use crate::icons::button::button;
use crate::i18n::msg;
use crate::icons::controls::{self, Entry, Item, Look};
use crate::icons::glyphs::{self, Shape, glyph};
use crate::state::replay_app::{ReplayCommand, ReplayMsg};
use crate::state::{App, Cell, Menu, Message};
use crate::theme::rule;

const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
const DAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];

/// `Sat, Dec 19, 2026, 09:00` in the chart's zone.
fn moment(time_ms: i64, zone: &str) -> String {
    let local = zentra_workspace::time::to_local_input(time_ms, zone);
    let Some((date, clock)) = local.split_once('T') else { return local };
    let mut parts = date.split('-').filter_map(|v| v.parse::<i64>().ok());
    let (Some(y), Some(m), Some(d)) = (parts.next(), parts.next(), parts.next()) else { return local };
    let weekday = (zentra_trading::paper::days_from_civil(y, m as u32, d as u32) + 4).rem_euclid(7) as usize;
    let month = MONTHS[(m.clamp(1, 12) - 1) as usize];
    format!("{}, {month} {d}, {y}, {clock}", DAYS[weekday])
}

fn run(c: ReplayCommand) -> Message {
    Message::Replay(ReplayMsg::Command(c))
}

fn face<'a>(content: impl Into<Element<'a, Message>>, width: f32, message: Option<Message>, on: bool, p: ChartPalette) -> Element<'a, Message> {
    let ink = if on { p.accent } else { p.text_muted };
    button(container(content).center(Length::Fill))
        .width(width)
        .height(30)
        .padding(0)
        .style(controls::face(p, on.then(|| with_alpha(p.accent, 0.18)), ink, Color::TRANSPARENT, 6.0))
        .on_press_maybe(message)
        .into()
}

fn icon<'a>(shape: &'static Shape, message: Option<Message>, on: bool, p: ChartPalette) -> Element<'a, Message> {
    let ink = if on { p.accent } else if message.is_some() { p.text_muted } else { p.text_muted.scale_alpha(0.45) };
    face(glyph(shape, 16.0, ink), 30.0, message, on, p)
}

/// An icon, a word and perhaps a chevron.
fn worded<'a>(lead: Option<&'static Shape>, word: &'a str, tail: Option<&'static Shape>, message: Message, on: bool, p: ChartPalette) -> Element<'a, Message> {
    let ink = if on { p.accent } else { p.text_muted };
    let mut line = Row::new().spacing(6).align_y(Alignment::Center);
    let mut width = controls::text_width(word, 13.0).ceil() + 22.0;
    if let Some(shape) = lead {
        line = line.push(glyph(shape, 16.0, ink));
        width += 22.0;
    }
    line = line.push(text(word).size(13).color(ink).wrapping(text::Wrapping::None));
    if let Some(shape) = tail {
        line = line.push(glyph(shape, 16.0, ink));
        width += 22.0;
    }
    face(line, width, Some(message), on, p)
}

fn track(p: ChartPalette, on: bool) -> impl Fn(&iced::Theme, slider::Status) -> slider::Style {
    let fill = if on { p.selected } else { p.selected.scale_alpha(0.45) };
    move |_, _| slider::Style {
        rail: slider::Rail {
            backgrounds: (fill.into(), p.border.into()),
            width: 4.0,
            border: iced::Border { radius: 2.0.into(), ..Default::default() },
        },
        handle: slider::Handle { shape: slider::HandleShape::Circle { radius: 7.0 }, background: if p.halo { p.knob() } else { fill }.into(), border_width: 2.0, border_color: p.bg },
    }
}

/// `label` with the keys bound to `command`, as its tooltip shows them.
fn with_keys(app: &App, command: &str, label: &str) -> String {
    let keys: Vec<String> = app.shortcuts.keys(command).iter().map(|k| super::prefs_view::pretty(k)).collect();
    if keys.is_empty() { label.into() } else { format!("{label} ({})", keys.join(", ")) }
}

fn tip<'a>(content: impl Into<Element<'a, Message>>, label: impl Into<String>, p: ChartPalette) -> Element<'a, Message> {
    controls::tip(content, label.into(), tooltip::Position::Top, p)
}

fn goto_menu<'a>(p: ChartPalette) -> Element<'a, Message> {
    let item = |label: &str, to| Entry::Item(Item::new(label, Some(Message::Replay(to))));
    let to = |label, to| item(label, ReplayMsg::GoTo(to));
    let list = vec![
        to(msg("replay.goto.session", "Next session"), GoTo::Session(None)),
        to(msg("replay.goto.asia", "Next Asian session"), GoTo::Session(Some(Session::Asia))),
        to(msg("replay.goto.london", "Next London session"), GoTo::Session(Some(Session::London))),
        to(msg("replay.goto.newyork", "Next New York session"), GoTo::Session(Some(Session::NewYork))),
        Entry::Separator,
        to(msg("replay.goto.day", "Next day"), GoTo::Day),
        to(msg("replay.goto.week", "Next week"), GoTo::Week),
        Entry::Separator,
        item(msg("replay.goto.custom", "Date and time…"), ReplayMsg::GoToAsk),
    ];
    controls::menu(list, Look::Values, 190.0, 400.0, p)
}

/// Every update interval; only one finer than some chart of the tab splits its bars.
fn interval_menu<'a>(tab: &Tab, chosen: &str, p: ChartPalette) -> Element<'a, Message> {
    let timeframes: Vec<&str> = tab.workspace.charts().iter().map(|c| c.timeframe.as_str()).collect();
    let mut list = Vec::new();
    for id in INTERVALS {
        if id == "auto" {
            list.push(Entry::Separator);
        }
        let on = interval_enabled(id, &timeframes);
        list.push(Entry::Item(Item { checked: id == chosen, ..Item::new(interval_label(id), on.then_some(Message::Replay(ReplayMsg::Interval(id)))) }));
    }
    controls::menu(list, Look::Values, 180.0, 400.0, p)
}

fn interval_label(id: &str) -> String {
    if id == "auto" { msg("replay.auto", "Auto").into() } else { zentra_core::format_timeframe_label(id) }
}

/// Asks for the date and time to go to.
pub fn goto_dialog<'a>(app: &App, typed: &str, at: Point, p: ChartPalette) -> Element<'a, Message> {
    let send = Message::Replay;
    let zone = app.zone();
    let note = msg("replay.goto.note", "In the chart's time zone ({zone}). The replay stops just before this time.").replace("{zone}", zone.trim_start_matches("Etc/"));
    let submit = send(ReplayMsg::GoToSubmit);
    let body = column![
        controls::field("2026-01-31 09:00", typed, |v| Message::Replay(ReplayMsg::GoToInput(v)), p).id("dialog-field").on_submit(submit.clone()),
        text(note).size(12).color(p.text_muted),
        row![
            Space::new().width(Length::Fill),
            controls::outline_button(msg("drawing.settings.cancel", "Cancel"), Some(send(ReplayMsg::GoToClose)), p),
            controls::outline_button(msg("replay.goto", "Go to"), Some(submit), p),
        ]
        .spacing(8),
    ]
    .spacing(12)
    .padding(16);
    controls::dialog(msg("replay.goto", "Go to").into(), "", body, (GOTO_WIDTH, None), at, send(ReplayMsg::GoToClose), Message::DialogGrab, p)
}

pub const GOTO_WIDTH: f32 = 380.0;

/// The bar gives up its counts first where it is narrow, then its words.
pub fn replay_bar<'a>(app: &'a App, tab: &'a Tab, focused: bool, p: ChartPalette) -> Element<'a, Message> {
    let bar = responsive(move |size| controls_row(app, tab, focused, size.width, p));
    column![rule(p), container(bar).height(39).style(crate::theme::chrome(p))].into()
}

fn controls_row<'a>(app: &'a App, tab: &'a Tab, focused: bool, room: f32, p: ChartPalette) -> Element<'a, Message> {
    let (Some(replay), Some(cell)) = (&tab.replay, app.cells.get(&(tab.id.clone(), tab.workspace.active().id.clone()))) else { return Space::new().into() };
    let cell: &'a Cell = cell;
    let bars = cell.all_bars();
    // The bar shown last; the replay may be loading the bars around it.
    let cursor = replay.cursor().and(cell.settled()).map(|b| b.time_ms).or(replay.cursor());
    let started = cursor.is_some();
    let left = cursor.map_or(0, |c| bars.len() - bars.partition_point(|b| b.time_ms <= c));
    let ready = |m: Message| started.then_some(m);
    let words = room > 860.0;
    let gap = if room > 720.0 { 6.0 } else { 2.0 };
    let sep = || {
        let line = container(Space::new().width(1).height(20)).style(move |_| container::Style { background: Some(p.border.into()), ..Default::default() });
        Element::from(container(line).padding([0.0, gap]))
    };
    let zone = tab.workspace.rest.get("timezone").and_then(|v| v.as_str()).unwrap_or("Etc/UTC");
    let speed_at = SPEEDS.iter().position(|s| s.0 == replay.speed().0).unwrap_or(0);
    let speed = slider(0.0..=(SPEEDS.len() - 1) as f32, speed_at as f32, |v| Message::Replay(ReplayMsg::Speed(v as usize))).width(72).height(30).style(track(p, true));
    let (first, last) = (bars.first().map_or(0, |b| b.time_ms), cell.newest().unwrap_or(1));
    let at = app.scrub.filter(|_| started && focused).or(cursor).unwrap_or(last);
    let scrub = slider(first as f64..=last.max(first + 1) as f64, at.clamp(first, last.max(first)) as f64, |v| Message::Replay(ReplayMsg::Scrub(v as i64)))
        .on_release(Message::Replay(ReplayMsg::ScrubDone))
        .height(30)
        .style(track(p, started));
    // Nothing to jump in before a start bar is picked.
    let scrub: Element<'a, Message> = if started { scrub.into() } else { stack![scrub, opaque(Space::new().width(Length::Fill).height(30))].into() };
    let open = |menu: Menu| focused && app.menu.as_ref() == Some(&menu);
    let goto = {
        let button = if words {
            worded(Some(&glyphs::GOTO), msg("replay.goto", "Go to"), Some(&glyphs::CHEVRON), Message::OpenMenu(Menu::Goto), open(Menu::Goto), p)
        } else {
            face(row![glyph(&glyphs::GOTO, 16.0, p.text_muted), glyph(&glyphs::CHEVRON, 16.0, p.text_muted)], 54.0, Some(Message::OpenMenu(Menu::Goto)), open(Menu::Goto), p)
        };
        let button = tip(button, msg("replay.goto.tip", "Jump to the next session, day or week, or to a date and time"), p);
        controls::popover(button, open(Menu::Goto).then(|| goto_menu(p)), Message::CloseMenu)
    };
    // The interval's button is as wide as its label.
    let interval = {
        let label = interval_label(replay.interval);
        let width = (controls::text_width(&label, 13.0).ceil() + 44.0).max(52.0);
        let line = row![text(label).size(13).color(p.text_muted), glyph(&glyphs::UP, 16.0, p.text_muted)].spacing(6).align_y(Alignment::Center);
        let button = face(line, width, Some(Message::OpenMenu(Menu::Interval)), false, p);
        let button = tip(button, msg("replay.interval.tip", "Update interval: the time each step of Play or Forward adds to the chart"), p);
        controls::popover(button, open(Menu::Interval).then(|| interval_menu(tab, replay.interval, p)), Message::CloseMenu)
    };
    let play = if replay.playing() {
        tip(icon(&glyphs::PAUSE, ready(run(ReplayCommand::Play)), true, p), with_keys(app, "desktop.replay.play", msg("replay.pause", "Pause")), p)
    } else {
        tip(icon(&glyphs::PLAY, ready(run(ReplayCommand::Play)), false, p), with_keys(app, "desktop.replay.play", msg("replay.play", "Play")), p)
    };
    let step = icon(&glyphs::STEP, ready(run(ReplayCommand::Step)), false, p);
    let mut group = row![
        play,
        interval,
        tip(step, with_keys(app, "desktop.replay.step", msg("replay.step", "Forward one update")), p),
        tip(container(speed).padding([0, 6]), msg("replay.speed", "Replay speed"), p),
    ];
    if room > 720.0 {
        group = group.push(container(text(replay.speed().0).size(12).color(p.text_muted)).width(36));
    }
    let group = group.push(goto).spacing(2).align_y(Alignment::Center);
    let pick = msg("replay.select", "Select bar");
    let select = if words {
        worded(Some(&glyphs::SELECT_BAR), pick, None, run(ReplayCommand::SelectBar), replay.picking, p)
    } else {
        icon(&glyphs::SELECT_BAR, Some(run(ReplayCommand::SelectBar)), replay.picking, p)
    };
    let mut bar = row![
        tip(select, msg("replay.select.tip", "Pick the bar to replay from (Esc cancels)"), p),
        sep(),
        group,
        sep(),
        container(scrub).padding([0, 8]).width(Length::Fill).max_width(406),
    ]
    .spacing(4)
    .align_y(Alignment::Center);
    if started {
        bar = bar.push(text(moment(at, zone)).size(12).font(iced::Font { weight: iced::font::Weight::Medium, ..zentra_chart::MONO }).color(p.bright).wrapping(text::Wrapping::None));
        if room > 980.0 {
            let left = format!("{} {}", crate::state::backtest_app::grouped(left as f64), msg("replay.left", "bars left"));
            bar = bar.push(text(left).size(12).color(p.text_muted).wrapping(text::Wrapping::None));
        }
    }
    if replay.picking || !started {
        let hint = if replay.picking {
            msg("replay.pick_hint", "Click a bar on the chart · Esc to cancel")
        } else {
            msg("replay.start_hint", "Select a bar to start")
        };
        bar = bar.push(container(text(hint).size(12).color(p.text_muted).wrapping(text::Wrapping::None)).padding([0, 12]));
    }
    let leave = || Some(Message::Replay(ReplayMsg::Leave));
    let ends = row![
        tip(icon(&glyphs::LIVE, leave(), false, p), msg("replay.live", "Jump to real time"), p),
        tip(icon(&glyphs::CROSS, leave(), false, p), msg("replay.leave", "Close replay"), p),
    ];
    bar = bar.push(sep()).push(ends.spacing(2));
    let bar = container(bar).width(Length::Fill).max_width(if started { 1253.0 } else { 1227.0 });
    container(bar).center_x(Length::Fill).center_y(Length::Fill).padding(Padding { left: 10.0, right: 10.0, ..Padding::ZERO }).into()
}
