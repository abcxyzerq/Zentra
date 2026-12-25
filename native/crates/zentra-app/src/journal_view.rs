//! The Journal's frame and pages, in the sizes of today's app.

use iced::widget::text::{Shaping, Wrapping};
use iced::widget::{Column, Row, Space, column, container, mouse_area, row, scrollable, stack, text, text_editor, text_input, tooltip};
use iced::{Alignment, Background, Border, Color, Element, Font, Length, Padding, Pixels, Size};
use zentra_chart::{ChartPalette, with_alpha};
use zentra_journal::format as fmt;
use zentra_journal::time::{self, Zone};
use zentra_journal::{Direction, JournalTrade, day_key};

use crate::icons::button::{self, button};
use crate::i18n::msg;
use crate::icons::controls::{self, face, medium, semibold};
use crate::icons::glyphs::{self, Shape, glyph};
use crate::state::journal_app::{Area, COLUMNS, Col, DIMENSIONS, Field, JournalMsg as J, JournalUi, Owner, Tab, cell};
use crate::state::{App, Message};

#[path = "journal_charts.rs"]
pub mod charts;

const RAIL: f32 = 300.0;
const DETAIL: f32 = 340.0;
/// Under this width a page stacks its side column under its work.
const NARROW: f32 = 760.0;
const ROW: f32 = 34.0;
const HEAD: f32 = 32.0;
const TOOLBAR: f32 = 45.0;

type El<'a> = Element<'a, Message>;

fn send(m: J) -> Message {
    Message::Journal(m)
}

/// Text on one line, `line` pixels high.
fn t<'a>(content: impl text::IntoFragment<'a>, size: f32, line: f32, color: Color) -> iced::widget::Text<'a> {
    text(content)
        .size(size)
        .line_height(Pixels(line))
        .color(color)
        .shaping(Shaping::Advanced)
        .wrapping(Wrapping::None)
}

fn small<'a>(content: impl text::IntoFragment<'a>, color: Color) -> iced::widget::Text<'a> {
    t(content, 12.0, 18.0, color)
}

/// Text that may take several lines.
fn para<'a>(content: impl text::IntoFragment<'a>, color: Color) -> iced::widget::Text<'a> {
    small(content, color).wrapping(Wrapping::Word)
}

/// How wide one line is in `font`.
pub fn width_of(label: &str, size: f32, font: Font) -> f32 {
    use iced::advanced::text::{Paragraph as _, Text};
    let paragraph = iced::advanced::graphics::text::Paragraph::with_text(Text {
        content: label,
        bounds: Size::INFINITE,
        size: size.into(),
        line_height: Default::default(),
        font,
        align_x: Default::default(),
        align_y: iced::alignment::Vertical::Top,
        shaping: Shaping::Advanced,
        wrapping: Wrapping::None,
    });
    paragraph.min_width()
}

/// Names an element, so that the layout test finds it.
fn tag<'a>(id: impl Into<String>, content: impl Into<El<'a>>) -> El<'a> {
    container(content).id(iced::widget::Id::from(id.into())).into()
}

fn filled(color: Color) -> impl Fn(&iced::Theme) -> container::Style {
    move |_| container::Style { background: Some(color.into()), ..Default::default() }
}

fn hline<'a>(color: Color) -> El<'a> {
    container(Space::new().width(Length::Fill).height(1)).style(filled(color)).into()
}

fn vline<'a>(color: Color) -> El<'a> {
    container(Space::new().width(1).height(Length::Fill)).style(filled(color)).into()
}

fn tone(p: ChartPalette, n: f64, rest: Color) -> Color {
    if n > 0.0 {
        p.up_text
    } else if n < 0.0 {
        p.down_text
    } else {
        rest
    }
}

fn hover<'a>(content: impl Into<El<'a>>, label: String, p: ChartPalette) -> El<'a> {
    tooltip(content, container(small(label, p.text)).padding([3, 7]).style(controls::popup(p, p.border, 6.0)), tooltip::Position::Bottom).into()
}

#[derive(Clone, Copy)]
enum Kind {
    Ghost,
    Outline,
    Primary,
}

/// The journal's text buttons: 26 high in 12 px, or 30 high in 13 px.
fn btn<'a>(label: impl text::IntoFragment<'a>, kind: Kind, big: bool, width: Length, message: Option<Message>, p: ChartPalette) -> El<'a> {
    let (height, size, pad) = if big { (30.0, 13.0, 12.0) } else { (26.0, 12.0, 9.0) };
    let (fill, ink, edge) = match kind {
        Kind::Ghost => (None, p.text_muted, Color::TRANSPARENT),
        Kind::Outline => (None, p.text, p.strong),
        Kind::Primary => (Some(p.selected), p.accent_text, p.selected),
    };
    let mut label = container(t(label, size, size * 1.4, ink).color_maybe(None::<Color>)).center_y(Length::Fill);
    if width != Length::Shrink {
        label = label.center_x(Length::Fill);
    }
    button(label)
        .height(height)
        .width(width)
        .padding([0.0, pad])
        .style(face(p, fill, ink, edge, 6.0))
        .on_press_maybe(message)
        .into()
}

fn icon_btn<'a>(shape: &'static Shape, label: &'static str, message: Option<Message>, p: ChartPalette) -> El<'a> {
    let ink = if message.is_some() { p.text_muted } else { p.text_muted.scale_alpha(0.4) };
    let button = button(container(glyph(shape, 16.0, ink)).center(Length::Fill))
        .width(30)
        .height(30)
        .padding(0)
        .style(face(p, None, ink, Color::TRANSPARENT, 6.0))
        .on_press_maybe(message);
    hover(button, label.to_string(), p)
}

fn input<'a>(placeholder: &str, value: &str, size: f32, pad: f32, on: impl Fn(String) -> Message + 'a, p: ChartPalette) -> El<'a> {
    text_input(placeholder, value)
        .on_input(on)
        .size(size)
        .line_height(Pixels(18.0))
        .padding([pad, 8.0])
        .style(move |_, status| {
            let edge = if matches!(status, text_input::Status::Focused { .. }) { p.accent } else { p.strong };
            text_input::Style {
                background: Color::TRANSPARENT.into(),
                border: Border { color: edge, width: 1.0, radius: 6.0.into() },
                icon: p.text_muted,
                placeholder: p.text_muted.scale_alpha(0.7),
                value: p.bright,
                selection: p.selected,
            }
        })
        .into()
}

fn area<'a>(content: &'a text_editor::Content, placeholder: &'a str, which: Area, p: ChartPalette) -> El<'a> {
    text_editor(content)
        .placeholder(placeholder)
        .on_action(move |a| send(J::Edit(which, a)))
        .key_binding(|press| controls::editor_keys(press, content))
        .size(14)
        .line_height(Pixels(19.6))
        .padding(9)
        .min_height(58.8)
        .style(move |_, status| {
            let edge = if matches!(status, text_editor::Status::Focused { .. }) { p.accent } else { p.strong };
            text_editor::Style {
                background: Color::TRANSPARENT.into(),
                border: Border { color: edge, width: 1.0, radius: 6.0.into() },
                placeholder: p.text_muted.scale_alpha(0.7),
                value: p.bright,
                selection: p.selected,
            }
        })
        .into()
}

fn field<'a>(name: impl text::IntoFragment<'a>, content: impl Into<El<'a>>, p: ChartPalette) -> Column<'a, Message> {
    column![small(name, p.text_muted), content.into()].spacing(6)
}

/// A block's heading, 24 high or as high as the button beside it.
fn heading<'a>(name: impl text::IntoFragment<'a>, extra: Option<El<'a>>, p: ChartPalette) -> El<'a> {
    let mut line = Row::new().align_y(Alignment::Center).spacing(8).push(container(t(name, 13.0, 19.5, p.bright).font(semibold())).width(Length::Fill));
    let height = if extra.is_some() { 26.0 } else { 24.0 };
    if let Some(extra) = extra {
        line = line.push(extra);
    }
    container(line).height(height).center_y(height).into()
}

fn scroll<'a>(content: impl Into<El<'a>>, p: ChartPalette) -> iced::widget::Scrollable<'a, Message> {
    scrollable(content).direction(controls::scrollbar()).style(controls::scroll_style(p))
}

fn empty<'a>(title: &'a str, body: &'a str, p: ChartPalette) -> El<'a> {
    let mut inner = Column::new().spacing(6).align_x(Alignment::Center);
    if !title.is_empty() {
        inner = inner.push(t(title, 16.0, 24.0, p.bright).font(semibold()));
    }
    inner = inner.push(t(body, 13.0, 19.5, p.text_muted).wrapping(Wrapping::Word));
    container(inner).center(Length::Fill).padding([40, 24]).into()
}

/// The four tabs, with the trades still to review counted.
pub fn tabs<'a>(app: &'a App, p: ChartPalette) -> El<'a> {
    let ui = &app.journal;
    let names = [
        (Tab::Overview, msg("journal.tab.overview", "Overview")),
        (Tab::Trades, msg("journal.tab.trades", "Trades")),
        (Tab::Calendar, msg("journal.tab.calendar", "Calendar")),
        (Tab::Reports, msg("journal.tab.reports", "Reports")),
    ];
    let mut bar = Row::new().align_y(Alignment::Center);
    for (tab, name) in names {
        let active = ui.tab == tab;
        let ink = if active { p.bright } else { p.text_muted };
        let mut label = row![t(name, 13.0, 18.0, ink).font(semibold())].spacing(6).align_y(Alignment::Center);
        let mut width = width_of(name, 13.0, semibold()) + 24.0;
        let count = ui.data.stats.to_review;
        if tab == Tab::Trades && count > 0 {
            let badge = count.to_string();
            let w = width_of(&badge, 10.0, semibold()) + 10.0;
            width += w + 6.0;
            label = label.push(
                container(t(badge, 10.0, 16.0, p.text_muted).font(semibold()))
                    .center_x(w)
                    .style(move |_| container::Style {
                        background: Some(with_alpha(p.bright, 0.06).into()),
                        border: Border { radius: 8.0.into(), ..Default::default() },
                        ..Default::default()
                    }),
            );
        }
        let fill = active.then_some(with_alpha(p.bright, 0.06));
        let tab_button = button(container(label).center(Length::Fill))
            .width(width)
            .height(36)
            .padding(0)
            .style(face(p, fill, ink, Color::TRANSPARENT, 6.0))
            .on_press(send(J::Tab(tab)));
        bar = bar.push(tag(format!("tab:{}", tab as u8), tab_button));
    }
    if app.front_tool().is_some() {
        return bar.into();
    }
    let dock = if ui.maximized {
        icon_btn(&glyphs::DOCK, msg("journal.dock", "Dock beside the charts"), Some(send(J::Maximize(false))), p)
    } else {
        icon_btn(&glyphs::COVER, msg("journal.cover", "Cover the charts"), Some(send(J::Maximize(true))), p)
    };
    bar.push(Space::new().width(10))
        .push(tag("dock", dock))
        .push(Space::new().width(2))
        .push(tag("close", icon_btn(&glyphs::CROSS, msg("journal.close", "Close"), Some(send(J::Close)), p)))
        .into()
}

/// The Journal over the charts, in `size`.
pub fn covering<'a>(app: &'a App, size: Size, p: ChartPalette) -> El<'a> {
    container(body(app, size, p)).width(size.width).height(size.height).style(filled(p.over(p.bg))).into()
}

/// The Journal as a panel beside the charts.
pub fn docked<'a>(app: &'a App, height: f32, p: ChartPalette) -> El<'a> {
    let width = app.journal.width;
    let top = container(tabs(app, p)).height(53).center_y(53).padding([0, 10]).width(Length::Fill).style(filled(p.over(p.surface)));
    let inner = column![top, hline(p.border), body(app, Size::new(width - 4.0, height - 54.0), p)];
    let grip = mouse_area(container(vline(p.border)).width(4).height(Length::Fill).align_x(Alignment::End))
        .interaction(iced::mouse::Interaction::ResizingColumn)
        .on_press(send(J::Grab));
    row![grip, container(inner).width(width - 4.0).height(Length::Fill).style(filled(p.over(p.bg)))].into()
}

fn body<'a>(app: &'a App, size: Size, p: ChartPalette) -> El<'a> {
    let ui = &app.journal;
    if let Some(error) = ui.error() {
        let kept = msg("journal.unreadable.kept", "The file is left as it is. Nothing is written over it.");
        let inner = column![
            t(msg("journal.unreadable", "The journal could not be read"), 16.0, 24.0, p.down_text).font(semibold()),
            para(error, p.text),
            para(kept, p.text_muted),
        ]
        .spacing(10);
        return tag("error", container(inner).width(size.width).height(size.height).padding(24));
    }
    let page = match ui.tab {
        Tab::Overview => overview(app, size, p),
        Tab::Trades => trades(app, size, p),
        Tab::Calendar => calendar(app, size, p),
        Tab::Reports => reports(app, size, p),
    };
    match &ui.save_error {
        Some(e) => stack![
            page,
            container(container(small(e.as_str(), p.down_text)).padding([4, 10]).style(controls::popup(p, p.down_text, 6.0)))
                .width(Length::Fill)
                .height(Length::Fill)
                .padding(10)
                .align_x(Alignment::Center)
                .align_y(Alignment::End)
        ]
        .into(),
        None => page,
    }
}

/// The page's work beside its side column; under it when the panel is narrow.
fn page<'a>(size: Size, work: impl FnOnce(Size) -> El<'a>, side: El<'a>, side_width: f32, p: ChartPalette) -> El<'a> {
    let pad = Padding { top: 12.0, right: 16.0, bottom: 20.0, left: 16.0 };
    if size.width < NARROW {
        let rail = container(side).width(size.width).padding(pad).style(filled(p.over(p.surface)));
        let all = column![work(size), hline(p.border), rail];
        return scroll(all, p).width(size.width).height(size.height).into();
    }
    let main = work(Size::new(size.width - side_width, size.height));
    let rail = scroll(container(side).padding(pad).width(side_width - 1.0), p).height(size.height);
    row![main, vline(p.border), container(rail).style(filled(p.over(p.surface)))].into()
}

/// Who the journal follows and how its sync went.
fn sync_line<'a>(ui: &'a JournalUi, stacked: bool, p: ChartPalette) -> El<'a> {
    let status = tag("status", small(ui.status.as_str(), p.text_muted));
    let sync = tag("sync", btn(msg("journal.sync", "Sync"), Kind::Ghost, false, Length::Shrink, Some(send(J::Sync)), p));
    let line = row![status].push(ui.syncs.then_some(sync)).spacing(8).align_y(Alignment::Center);
    let who = ui.who();
    if !stacked {
        return row![tag("who", small(who, p.text)), line].spacing(8).align_y(Alignment::Center).into();
    }
    if who.is_empty() {
        return line.into();
    }
    column![tag("who", small(who, p.text)), line].into()
}

/// One figure of a row: its name over its value.
struct Figure {
    name: &'static str,
    value: String,
    color: Color,
    title: String,
}

fn figure(name: &'static str, value: String, color: Color) -> Figure {
    Figure { name, value, color, title: String::new() }
}

fn figures<'a>(id: &str, list: Vec<Figure>, gap: f32, width: f32, p: ChartPalette) -> El<'a> {
    let mut lines = Column::new().spacing(12);
    let mut line = Row::new().spacing(gap);
    let mut used = 0.0;
    for (i, f) in list.into_iter().enumerate() {
        let w = width_of(&f.value, 20.0, semibold()).max(width_of(f.name, 13.0, zentra_chart::TABULAR));
        if used > 0.0 && used + gap + w > width {
            lines = lines.push(std::mem::replace(&mut line, Row::new().spacing(gap)));
            used = 0.0;
        }
        used += w + if used > 0.0 { gap } else { 0.0 };
        let inner = column![
            tag(format!("{id}:dt:{i}"), t(f.name, 13.0, 18.0, p.text_muted)),
            tag(format!("{id}:dd:{i}"), t(f.value, 20.0, 26.0, f.color).font(semibold())),
        ]
        .width(w);
        line = line.push(if f.title.is_empty() { inner.into() } else { hover(inner, f.title, p) });
    }
    lines.push(line).into()
}

fn count(n: usize, one_id: &str, one: &'static str, many_id: &str, many: &'static str) -> String {
    if n == 1 { msg(one_id, one) } else { msg(many_id, many) }.replace("{}", &n.to_string())
}

fn trades_count(n: usize) -> String {
    count(n, "journal.count.trade", "{} trade", "journal.count.trades", "{} trades")
}

/// One of today's or a day's trades, which opens it.
fn trade_row<'a>(trade: &JournalTrade, detail: String, p: ChartPalette) -> El<'a> {
    let line = row![
        t(format!("{} {}", trade.symbol, trade.direction.label().to_lowercase()), 13.0, 19.5, p.text),
        container(small(detail, p.text_muted)).width(Length::Fill),
        t(fmt::signed(trade.net), 13.0, 19.5, tone(p, trade.net, p.text)),
    ]
    .spacing(8)
    .align_y(Alignment::Center);
    button(container(line).center_y(Length::Fill))
        .height(32)
        .width(Length::Fill)
        .padding([0, 8])
        .style(face(p, None, p.text, Color::TRANSPARENT, 6.0))
        .on_press(send(J::Open(Some(trade.key.clone()), false)))
        .into()
}

fn meter<'a>(share: f64, color: Color, width: f32, p: ChartPalette) -> El<'a> {
    let fill = container(Space::new().width((share.clamp(0.0, 1.0) as f32) * width).height(4)).style(filled(color));
    container(fill).width(width).style(filled(with_alpha(p.text, 0.1))).into()
}

// ---- Overview ----

fn overview<'a>(app: &'a App, size: Size, p: ChartPalette) -> El<'a> {
    let side = overview_side(app, p);
    page(size, |s| overview_work(app, s, size.width < NARROW, p), side, RAIL, p)
}

fn overview_work<'a>(app: &'a App, size: Size, narrow: bool, p: ChartPalette) -> El<'a> {
    let ui = &app.journal;
    let zone = app.journal_zone();
    let d = &ui.data;
    let s = &d.stats;
    let w = size.width;
    if ui.trades.is_empty() {
        let (title, body) = if ui.account.is_empty() {
            (
                msg("journal.empty.journal", "Your journal is empty"),
                msg("journal.empty.login", "Log in to an account in MetaTrader 5 with the ZentraBridge Expert Advisor running."),
            )
        } else {
            (msg("journal.empty.trades", "No closed trades yet"), msg("journal.empty.account", "Trades this account closes show here."))
        };
        let inner = empty(title, body, p);
        return container(inner).width(w).height(if narrow { 300.0 } else { size.height }).into();
    }
    let dash = || "—".to_string();
    let or_signed = |v: Option<f64>| v.map_or_else(dash, fmt::signed);
    let b = p.bright;
    let range = format!("{}, {} – {}", trades_count(s.trades), fmt::short_day(&d.days.0), fmt::short_day(&d.days.1));
    let wins = format!(
        "{}, {}",
        count(s.wins, "journal.count.win", "{} win", "journal.count.wins", "{} wins"),
        count(s.losses, "journal.count.loss", "{} loss", "journal.count.losses", "{} losses")
    );
    let top = vec![
        Figure { title: range, ..figure(msg("journal.net", "Net"), fmt::signed(s.net), tone(p, s.net, b)) },
        Figure { title: msg("journal.pf.title", "Profit factor: gross win ÷ gross loss").into(), ..figure("PF", fmt::ratio(s.profit_factor), b) },
        Figure { title: wins, ..figure(msg("journal.win", "Win"), fmt::pct(s.win_rate), b) },
        Figure { title: msg("journal.avg.title", "Net per trade").into(), ..figure(msg("journal.avg", "Avg"), fmt::signed(s.expectancy.unwrap_or(0.0)), b) },
        Figure { title: msg("journal.avg_r.title", "On trades with an SL").into(), ..figure(msg("journal.avg_r", "Avg R"), fmt::rr(s.avg_r, false), b) },
        Figure {
            title: msg("journal.max_dd.title", "Deepest fall of the net P&L from its high").into(),
            ..figure(msg("journal.max_dd", "Max DD"), if s.max_drawdown > 0.0 { format!("−{}", fmt::money(s.max_drawdown)) } else { fmt::money(0.0) }, b)
        },
        figure(msg("journal.green_days", "Green days"), of(d.green_days, d.trading_days), b),
        Figure { title: msg("journal.avg_hold.title", "First entry to last exit").into(), ..figure(msg("journal.avg_hold", "Avg hold"), fmt::duration(s.avg_hold_ms), b) },
    ];
    let head = container(figures("top", top, 40.0, w - 40.0, p)).padding([14, 20]).width(w);
    let first = if narrow { 0.0 } else { size.height.max(440.0) };
    // The curve takes two parts of the height and the days one.
    let (curve_h, days_h) = if narrow {
        (220.0, 130.0)
    } else {
        let free = first - 115.0;
        let days = 13.0 + (free - 13.0) / 3.0;
        (free - days, days)
    };
    let curve = tag("curve", charts::curve(&d.curve, Size::new(w - 20.0, curve_h), charts::Axis::Day, zone, &ui.charts.curve, p));
    let bars = tag("days", charts::day_bars(&d.day_bars, Size::new(w - 84.0, days_h - 13.0), &ui.charts.bars, p));
    let days = column![hline(p.border), Space::new().height(12), bars];
    let first = column![
        head,
        hline(p.border),
        Space::new().height(16),
        row![Space::new().width(20), curve],
        Space::new().height(14),
        row![Space::new().width(20), days],
        Space::new().height(12),
    ];

    let block = |content: Column<'a, Message>| column![hline(p.border), container(content.spacing(10)).padding(Padding { top: 14.0, right: 20.0, bottom: 18.0, left: 20.0 }).width(w)];
    let hourly = block(column![
        heading(msg("journal.hourly", "P&L by hour opened"), None, p),
        charts::hourly(&d.hourly, Size::new(w - 40.0, 180.0), &ui.charts.hourly, p),
    ]);
    let mut activity = Column::new();
    if let Some(a) = &d.activity {
        let days = count(a.active_days as usize, "journal.act.day", "{} active day", "journal.act.days", "{} active days");
        let meta = msg("journal.act.meta", "{days} in the last year · streak {streak} · best {best}")
            .replace("{days}", &days)
            .replace("{streak}", &a.streak.to_string())
            .replace("{best}", &a.best_streak.to_string());
        let mut legend = Row::new().spacing(4).align_y(Alignment::Center).push(t(msg("journal.act.less", "Less"), 11.0, 13.0, p.text_muted));
        for level in 0..=4 {
            let color = charts::level(level, p);
            legend = legend.push(container(Space::new().width(11).height(11)).style(move |_| container::Style {
                background: Some(color.into()),
                border: Border { radius: 3.0.into(), ..Default::default() },
                ..Default::default()
            }));
        }
        legend = legend.push(t(msg("journal.act.more", "More"), 11.0, 13.0, p.text_muted));
        let title = row![t(msg("journal.act", "Activity"), 13.0, 19.5, p.bright).font(semibold()), small(meta, p.text_muted)]
            .spacing(8)
            .align_y(Alignment::Center);
        activity = activity
            .push(container(title).height(24).center_y(24))
            .push(charts::activity(a, w - 40.0, &ui.charts.activity, p))
            .push(container(legend).align_right(Length::Fill));
    }
    let streak = match s.streak {
        n if n > 0 => count(n as usize, "journal.count.win", "{} win", "journal.count.wins", "{} wins"),
        n if n < 0 => count(-n as usize, "journal.count.loss", "{} loss", "journal.count.losses", "{} losses"),
        _ => dash(),
    };
    let ratio = match (s.avg_win, s.avg_loss) {
        (Some(win), Some(loss)) if loss != 0.0 => fmt::ratio(Some(win / -loss)),
        _ => dash(),
    };
    let day = |name, best: &Option<(String, f64)>| Figure {
        title: best.as_ref().map_or(String::new(), |d| fmt::short_day(&d.0)),
        ..figure(name, or_signed(best.as_ref().map(|d| d.1)), b)
    };
    let runs = vec![
        figure(msg("journal.trades", "Trades"), s.trades.to_string(), b),
        figure(msg("journal.avg_win", "Avg win"), or_signed(s.avg_win), b),
        figure(msg("journal.avg_loss", "Avg loss"), or_signed(s.avg_loss), b),
        Figure { title: msg("journal.ratio.title", "Average win ÷ average loss").into(), ..figure(msg("journal.ratio", "Win ÷ loss"), ratio, b) },
        figure(msg("journal.streak", "Streak"), streak, b),
        figure(msg("journal.runs", "Longest runs"), format!("{}W {}L", s.longest_win_streak, s.longest_loss_streak), b),
        day(msg("journal.best_day", "Best day"), &s.best_day),
        day(msg("journal.worst_day", "Worst day"), &s.worst_day),
    ];
    let all = column![first, hourly, block(activity), block(column![figures("runs", runs, 40.0, w - 40.0, p)])].width(w);
    if narrow { all.into() } else { scroll(all, p).width(w).height(size.height).into() }
}

fn of(part: usize, all: usize) -> String {
    msg("journal.of", "{a} of {b}").replace("{a}", &part.to_string()).replace("{b}", &all.to_string())
}

fn overview_side<'a>(app: &'a App, p: ChartPalette) -> El<'a> {
    let ui = &app.journal;
    let zone = app.journal_zone();
    let plan_hint = msg("journal.plan.hint", "Bias, levels, what you wait for.");
    let plan = column![heading(msg("journal.plan", "Plan"), None, p), tag("plan", area(&ui.fields.today_plan, plan_hint, Area::TodayPlan, p))].spacing(10);

    let left = ui.data.stats.to_review;
    let review = (left > 0).then(|| {
        let label = msg("journal.to_review_n", "{} to review").replace("{}", &left.to_string());
        tag("review", btn(label, Kind::Ghost, false, Length::Shrink, Some(send(J::Open(None, true))), p))
    });
    let mine = &ui.data.today;
    let mut today = column![heading(msg("journal.today", "Today"), review, p)].spacing(10);
    let limit = ui.rules().and_then(|r| r.max_trades).unwrap_or(0.0);
    let mut list = Column::new();
    if limit > 0.0 {
        let n = mine.len() as f64;
        let reached = n >= limit;
        let label = if reached { msg("journal.limit.reached", "Daily trade limit reached: {n} of {limit}.") } else { msg("journal.limit.taken", "{n} of {limit} trades taken") };
        let label = label.replace("{n}", &mine.len().to_string()).replace("{limit}", &limit.to_string());
        let color = if reached { p.down_text } else { p.accent };
        today = today.push(column![para(label, p.text_muted), meter(n / limit, color, RAIL - 33.0, p)].spacing(8));
    } else {
        // An empty limit block still takes its gap, and the column drops a child of no height.
        today = today.push(Space::new().height(0.01));
    }
    for &i in mine {
        if let Some(trade) = ui.trades.get(i) {
            list = list.push(trade_row(trade, fmt::clock(trade.closed_at, zone), p));
        }
    }
    if mine.is_empty() {
        list = list.push(tag("none", container(small(msg("journal.today.none", "No trades closed today."), p.text_muted)).padding([0, 8]).width(Length::Fill)));
    }
    // The rows reach into the column's padding by their own.
    today = today.push(container(list).padding(Padding { left: -8.0, right: -8.0, ..Padding::ZERO }));

    let block = |content: El<'a>| column![hline(p.border), container(content).padding(Padding { top: 12.0, ..Padding::ZERO })];
    column![
        sync_line(ui, true, p),
        plan,
        block(today.into()),
        block(rules(ui, p)),
    ]
    .spacing(14)
    .into()
}

fn rules<'a>(ui: &'a JournalUi, p: ChartPalette) -> El<'a> {
    let account = ui.account_data();
    let button = (account.is_some() && ui.rules_form.is_none()).then(|| {
        let label = if ui.rules().is_some() { msg("journal.rules.edit", "Edit") } else { msg("journal.rules.set", "Set rules") };
        tag("set-rules", btn(label, Kind::Ghost, false, Length::Shrink, Some(send(J::EditRules)), p))
    });
    let content = column![heading(msg("journal.rules", "Account rules"), button, p)].spacing(10);
    let hint = |text: &'static str| tag("rules-hint", para(text, p.text_muted));
    let width = RAIL - 33.0;
    if account.is_none() {
        return content.push(hint(msg("journal.rules.no_account", "No account yet."))).into();
    }
    if let Some(form) = &ui.rules_form {
        let names = [
            msg("journal.rules.start", "Starting balance"),
            msg("journal.rules.target", "Profit target"),
            msg("journal.rules.max_loss", "Max loss"),
            msg("journal.rules.daily", "Daily loss"),
            msg("journal.rules.per_day", "Trades per day"),
        ];
        let cell = |i: usize| field(names[i], input("", &form[i], 14.0, 8.0, move |v| send(J::Rule(i, v)), p), p).width(Length::Fill);
        let mut actions = row![
            btn(msg("journal.save", "Save"), Kind::Primary, true, Length::Shrink, Some(send(J::SaveRules)), p),
            btn(msg("journal.cancel", "Cancel"), Kind::Ghost, true, Length::Shrink, Some(send(J::CancelRules)), p),
        ]
        .spacing(8);
        if ui.rules().is_some() {
            actions = actions.push(btn(msg("journal.remove", "Remove"), Kind::Ghost, true, Length::Shrink, Some(send(J::RemoveRules)), p));
        }
        return content
            .push(row![cell(0), cell(1)].spacing(10))
            .push(row![cell(2), cell(3)].spacing(10))
            .push(row![cell(4), Space::new().width(Length::Fill)].spacing(10))
            .push(actions)
            .into();
    }
    let (Some(rules), Some(progress)) = (ui.rules(), &ui.data.rules) else {
        return content.push(hint(msg("journal.rules.hint", "Set a challenge's limits to track its target, max loss and daily loss."))).into();
    };
    let line = |name: &'static str, value: String, color: Color| {
        row![container(small(name, p.text_muted)).width(Length::Fill), small(value, color).font(semibold())]
    };
    let warn = |share: f64| if share >= 0.8 { p.down_text } else { p.accent };
    let room = rules.max_loss - (-progress.profit).max(0.0);
    let day_room = rules.daily_loss - (-progress.today_net).max(0.0);
    let body = column![
        line(msg("journal.rules.room", "Room to max loss"), fmt::money(room), if room <= 0.0 { p.down_text } else { p.bright }),
        meter(1.0 - progress.max_loss, warn(progress.max_loss), width, p),
        line(
            msg("journal.rules.today", "Today's loss limit"),
            msg("journal.rules.left", "{} left").replace("{}", &fmt::money(day_room)),
            if day_room <= 0.0 { p.down_text } else { p.bright }
        ),
        meter(1.0 - progress.daily_loss, warn(progress.daily_loss), width, p),
        line(
            msg("journal.rules.goal", "Target"),
            format!("{} / {}", fmt::signed(progress.profit), fmt::money(rules.profit_target)),
            tone(p, progress.profit, p.bright)
        ),
        meter(progress.target, p.up_text, width, p),
    ]
    .spacing(8);
    content.push(body).into()
}

// ---- Trades ----

fn col_name(col: Col) -> &'static str {
    match col {
        Col::Closed => msg("journal.col.closed", "Closed"),
        Col::Symbol => msg("journal.col.symbol", "Symbol"),
        Col::Side => msg("journal.col.side", "Side"),
        Col::Lots => msg("journal.col.lots", "Lots"),
        Col::Held => msg("journal.col.held", "Held"),
        Col::R => "R",
        Col::Net => msg("journal.col.net", "P&L"),
        Col::Rating => msg("journal.col.rating", "Rating"),
        Col::Setup => msg("journal.col.setup", "Setup"),
        Col::Tags => msg("journal.col.tags", "Tags"),
        Col::Reviewed => "",
    }
}

fn right_aligned(col: Col) -> bool {
    matches!(col, Col::Lots | Col::Held | Col::R | Col::Net)
}

/// The column widths: the spare room shared out by what each column's longest text needs.
pub fn column_widths(ui: &JournalUi, total: f32) -> Vec<f32> {
    let needs: Vec<f32> = COLUMNS
        .iter()
        .enumerate()
        .map(|(i, col)| {
            if *col == Col::Reviewed {
                return 0.0;
            }
            let widest = ui.widest.get(i).map_or("", String::as_str);
            width_of(col_name(*col), 12.0, medium()).max(width_of(widest, 13.0, zentra_chart::TABULAR)) + 20.0
        })
        .collect();
    let sum: f32 = needs.iter().sum();
    let share = ((total - 28.0) / sum).max(1.0);
    needs.iter().enumerate().map(|(i, n)| if COLUMNS[i] == Col::Reviewed { 28.0 } else { n * share }).collect()
}

fn table_cell<'a>(content: El<'a>, width: f32, height: f32, right: bool) -> El<'a> {
    let align = if right { Alignment::End } else { Alignment::Start };
    container(content).width(width).height(height).padding([0, 10]).align_x(align).center_y(height).clip(true).into()
}

fn segments<'a, T: PartialEq + Copy + 'a>(id: &str, options: [(T, &'static str); 3], chosen: T, on: fn(T) -> J, p: ChartPalette) -> El<'a> {
    let mut group = Row::new().spacing(2).padding(2);
    for (i, (value, label)) in options.into_iter().enumerate() {
        let active = value == chosen;
        let ink = if active { p.bright } else { p.text_muted };
        let width = width_of(label, 12.0, medium()) + 16.0;
        let choice = button(container(t(label, 12.0, 18.0, ink).font(medium())).center(Length::Fill))
            .width(width)
            .height(24)
            .padding(0)
            .style(face(p, active.then_some(with_alpha(p.bright, 0.12)), ink, Color::TRANSPARENT, 5.0))
            .on_press(send(on(value)));
        group = group.push(tag(format!("{id}:{i}"), choice));
    }
    container(group)
        .style(move |_| container::Style {
            background: Some(with_alpha(p.bright, 0.06).into()),
            border: Border { radius: 7.0.into(), ..Default::default() },
            ..Default::default()
        })
        .into()
}

fn trades<'a>(app: &'a App, size: Size, p: ChartPalette) -> El<'a> {
    let ui = &app.journal;
    let narrow = size.width < NARROW;
    match ui.open_trade() {
        Some(trade) => {
            let side = detail(app, trade, p);
            page(size, |s| table(app, Size::new(s.width, if narrow { 430.0 } else { s.height }), p), side, DETAIL, p)
        }
        None => table(app, size, p),
    }
}

fn table<'a>(app: &'a App, size: Size, p: ChartPalette) -> El<'a> {
    let ui = &app.journal;
    let zone = app.journal_zone();
    let w = size.width;
    let search = container(input(
        &controls::fit(msg("journal.search", "Search symbol, tag, setup, note"), 13.0, 180.0),
        &ui.filter.query,
        13.0,
        5.0,
        |v| send(J::Search(v)),
        p,
    ))
    .width(200);
    let wins = segments(
        "wins",
        [(None, msg("journal.all", "All")), (Some(true), msg("journal.wins", "Wins")), (Some(false), msg("journal.losses", "Losses"))],
        ui.filter.wins,
        J::Wins,
        p,
    );
    let side = segments(
        "side",
        [(None, msg("journal.both", "Both")), (Some(Direction::Long), msg("journal.long", "Long")), (Some(Direction::Short), msg("journal.short", "Short"))],
        ui.filter.side,
        J::Side,
        p,
    );
    let review = segments(
        "reviewed",
        [(None, msg("journal.any", "Any")), (Some(false), msg("journal.todo", "To review")), (Some(true), msg("journal.done", "Reviewed"))],
        ui.filter.reviewed,
        J::Reviewed,
        p,
    );
    let count_label = tag("count", small(trades_count(ui.shown.len()), p.text_muted));
    let filters = row![tag("search", search), wins, side, review].spacing(8).align_y(Alignment::Center);
    let status = row![count_label, sync_status(ui, p)].spacing(8).align_y(Alignment::Center);
    // The count and sync move under the filters where one line cannot hold them.
    let one_line = w >= 1000.0;
    let (bar, bar_h): (El<'a>, f32) = if one_line {
        (row![filters, Space::new().width(Length::Fill), status].align_y(Alignment::Center).into(), TOOLBAR)
    } else {
        (column![scrollable(filters).direction(scrollable::Direction::Horizontal(scrollable::Scrollbar::new().width(0).scroller_width(0))), status].spacing(6).into(), 72.0)
    };
    let bar = container(bar).width(w).height(bar_h - 1.0).center_y(bar_h - 1.0).padding([0, 14]);

    // A narrow panel scrolls the table sideways instead of crushing it.
    let inner = w.max(760.0);
    let widths = column_widths(ui, inner);
    let mut head = Row::new();
    for (i, col) in COLUMNS.iter().enumerate() {
        let mut label = row![t(col_name(*col), 12.0, 18.0, p.text_muted).font(medium())].spacing(4).align_y(Alignment::Center);
        if ui.sort.0 == *col {
            label = label.push(t(if ui.sort.1 { "▲" } else { "▼" }, 9.0, 13.5, p.text_muted));
        }
        let content = table_cell(label.into(), widths[i], HEAD - 1.0, right_aligned(*col));
        let sortable = *col != Col::Tags;
        let header = button(content).padding(0).style(face(p, None, p.text_muted, Color::TRANSPARENT, 0.0)).on_press_maybe(sortable.then(|| send(J::Sort(*col))));
        head = head.push(tag(format!("th:{i}"), header));
    }
    let line = with_alpha(p.text_muted, 0.08);
    let view_h = (size.height - bar_h - HEAD).max(ROW);
    // Only the rows on screen are built.
    let total = ui.shown.len();
    let first = ((ui.scroll / ROW) as usize).min(total.saturating_sub(1));
    let last = (first + (view_h / ROW) as usize + 2).min(total);
    let mut rows = Column::new().push(Space::new().height(first as f32 * ROW));
    for (n, &index) in ui.shown.get(first..last).unwrap_or_default().iter().enumerate() {
        rows = rows.push(table_row(ui, &ui.trades[index], first + n, &widths, zone, line, p));
    }
    rows = rows.push(Space::new().height((total - last) as f32 * ROW));
    let body: El<'a> = if total == 0 {
        container(empty("", msg("journal.no_match", "No trades match."), p)).height(view_h).width(inner).into()
    } else {
        scroll(rows, p).on_scroll(|v| send(J::Scrolled(v.absolute_offset().y))).width(inner).height(view_h).into()
    };
    let grid = column![head, hline(line), body].width(inner);
    let sideways = scrollable(grid).direction(scrollable::Direction::Horizontal(scrollable::Scrollbar::new().width(4).scroller_width(4))).style(controls::scroll_style(p)).width(w);
    column![bar, hline(p.border), sideways].width(w).height(size.height).into()
}

/// The toolbar's sync: the account stays on the other pages, where there is room.
fn sync_status<'a>(ui: &'a JournalUi, p: ChartPalette) -> El<'a> {
    let status = tag("status", small(ui.status.as_str(), p.text_muted));
    let sync = tag("sync", btn(msg("journal.sync", "Sync"), Kind::Ghost, false, Length::Shrink, Some(send(J::Sync)), p));
    let line = row![status].push(ui.syncs.then_some(sync)).spacing(8).align_y(Alignment::Center);
    hover(line, ui.who(), p)
}

fn table_row<'a>(ui: &'a JournalUi, trade: &JournalTrade, n: usize, widths: &[f32], zone: Zone, line: Color, p: ChartPalette) -> El<'a> {
    let mut cells = Row::new();
    for (i, col) in COLUMNS.iter().enumerate() {
        let color = match col {
            Col::Net => tone(p, trade.net, p.text_muted),
            Col::Reviewed => p.text_muted,
            _ => p.text,
        };
        let content = tag(format!("td:{n}:{i}"), t(cell(trade, *col, zone), 13.0, 19.5, color));
        cells = cells.push(table_cell(content, widths[i], ROW - 1.0, right_aligned(*col)));
    }
    let selected = ui.selected.as_deref() == Some(trade.key.as_str());
    let fill = selected.then_some(with_alpha(p.accent, 0.14));
    let press = button(cells).padding(0).style(face(p, fill, p.text, Color::TRANSPARENT, 0.0)).on_press(send(J::Select(Some(trade.key.clone()))));
    column![press, hline(line)].into()
}

fn detail<'a>(app: &'a App, trade: &JournalTrade, p: ChartPalette) -> El<'a> {
    let ui = &app.journal;
    let zone = app.journal_zone();
    let at = ui.shown.iter().position(|&i| ui.trades[i].key == trade.key);
    let step = |by: isize| {
        let next = ui.shown.get(at?.checked_add_signed(by)?)?;
        Some(send(J::Select(Some(ui.trades[*next].key.clone()))))
    };
    let title = row![
        tag("title", t(format!("{} {}", trade.symbol, trade.direction.label().to_lowercase()), 16.0, 24.0, p.bright).font(semibold())),
        container(small(msg("journal.lots_n", "{} lots").replace("{}", &fmt::price(Some(trade.volume))), p.text_muted).font(semibold())).padding(Padding { top: 4.0, ..Padding::ZERO }),
        Space::new().width(Length::Fill),
        tag("net", t(fmt::signed(trade.net), 16.0, 24.0, tone(p, trade.net, p.bright)).font(semibold())),
    ]
    .spacing(8);
    let position = at.map_or(String::new(), |at| {
        msg("journal.of", "{a} of {b}").replace("{a}", &(at + 1).to_string()).replace("{b}", &ui.shown.len().to_string())
    });
    let nav = row![
        tag("newer", icon_btn(&glyphs::LEFT, msg("journal.newer", "Newer trade"), step(-1), p)),
        tag("older", icon_btn(&glyphs::RIGHT, msg("journal.older", "Older trade"), step(1), p)),
        tag("position", small(position, p.text_muted)),
        Space::new().width(Length::Fill),
        tag("shut", icon_btn(&glyphs::CROSS, msg("journal.close", "Close"), Some(send(J::Select(None))), p)),
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    let facts = [
        (msg("journal.opened", "Opened"), fmt::when(trade.opened_at, zone), msg("journal.col.closed", "Closed"), fmt::when(trade.closed_at, zone)),
        (msg("journal.entry", "Entry"), fmt::price(Some(trade.entry)), msg("journal.exit", "Exit"), fmt::price(Some(trade.exit))),
        (msg("journal.col.held", "Held"), fmt::duration(Some((trade.closed_at - trade.opened_at) as f64)), "R", fmt::rr(trade.r, true)),
    ];
    let widest = |names: [&str; 3]| names.iter().fold(0.0f32, |m, n| m.max(width_of(n, 12.0, zentra_chart::TABULAR)));
    let (first, third) = (widest([facts[0].0, facts[1].0, facts[2].0]), widest([facts[0].2, facts[1].2, facts[2].2]));
    let value = (DETAIL - 33.0 - first - third - 36.0) / 2.0;
    let mut grid = Column::new().spacing(6);
    for (i, (a, b, c, d)) in facts.into_iter().enumerate() {
        grid = grid.push(
            row![
                container(small(a, p.text_muted)).width(first),
                tag(format!("fact:{i}:0"), container(small(b, p.bright)).width(value)),
                container(small(c, p.text_muted)).width(third),
                tag(format!("fact:{i}:1"), container(small(d, p.bright)).width(value)),
            ]
            .spacing(12),
        );
    }

    let rating = trade.note.rating.unwrap_or(0.0);
    let mut stars = Row::new().spacing(2).align_y(Alignment::Center);
    for v in 1..=5u8 {
        let ink = if f64::from(v) <= rating { p.accent } else { p.text_muted };
        let star = button(container(t("★", 18.0, 18.0, ink)).center(Length::Fill))
            .width(17)
            .height(18)
            .padding(0)
            .style(face(p, None, ink, Color::TRANSPARENT, 3.0))
            .on_press(send(J::Rate(v)));
        stars = stars.push(tag(format!("star:{v}"), star));
    }
    let done = trade.note.is_reviewed();
    let mark = if done { msg("journal.reviewed_mark", "Reviewed ✓") } else { msg("journal.mark", "Mark reviewed") };
    let mark = btn(mark, if done { Kind::Outline } else { Kind::Primary }, true, Length::Shrink, Some(send(J::MarkReviewed)), p);
    let rating_row = row![stars, Space::new().width(Length::Fill), tag("mark", mark)].align_y(Alignment::Center);

    let level = |name: &'static str, which: Field, id: &str| {
        let value = &ui.fields.text[which as usize];
        field(name, tag(id, input("0", value, 14.0, 8.0, move |v| send(J::Field(which, v)), p)), p).width(Length::Fill)
    };
    let line = |name: &'static str, which: Field, hint: &'static str, id: &str| {
        let value = &ui.fields.text[which as usize];
        field(name, tag(id, input(hint, value, 13.0, 5.0, move |v| send(J::Field(which, v)), p)), p)
    };

    let mut executions = Column::new().spacing(4);
    let rows: Vec<[(String, Color); 4]> = trade
        .deals
        .iter()
        .map(|d| {
            let side = if d.kind == "buy" { msg("journal.buy", "Buy") } else { msg("journal.sell", "Sell") };
            [
                (fmt::when(d.time, zone), p.text_muted),
                (format!("{side} {}", d.entry), p.text),
                (format!("{} @ {}", fmt::price(Some(d.volume)), fmt::price(Some(d.price))), p.text),
                (fmt::signed(d.net()), tone(p, d.net(), p.text)),
            ]
        })
        .collect();
    let column_width = |c: usize| rows.iter().fold(0.0f32, |m, r| m.max(width_of(&r[c].0, 12.0, zentra_chart::TABULAR))).ceil();
    let (w0, w1) = (column_width(0), column_width(1));
    for (i, r) in rows.into_iter().enumerate() {
        let [a, b, c, d] = r;
        executions = executions.push(
            row![
                tag(format!("exec:{i}:0"), container(small(a.0, a.1)).width(w0)),
                tag(format!("exec:{i}:1"), container(small(b.0, b.1)).width(w1)),
                tag(format!("exec:{i}:2"), container(small(c.0, c.1)).width(Length::Fill).align_x(Alignment::End)),
                tag(format!("exec:{i}:3"), container(small(d.0, d.1)).width(50).align_x(Alignment::End)),
            ]
            .spacing(12),
        );
    }
    let notes_hint = msg("journal.notes.hint", "Why you took it, how you managed it, what to repeat.");
    column![
        title,
        nav,
        grid,
        rating_row,
        row![level("SL", Field::Sl, "sl"), level("TP", Field::Tp, "tp")].spacing(10),
        line(msg("journal.col.setup", "Setup"), Field::Setup, msg("journal.setup.hint", "Breaker, FVG retest, …"), "setup"),
        line(msg("journal.tags", "Tags, comma separated"), Field::Tags, msg("journal.tags.hint", "A+, London, news"), "tags"),
        line(msg("journal.mistakes", "Mistakes, comma separated"), Field::Mistakes, msg("journal.mistakes.hint", "Moved stop, early exit"), "mistakes"),
        field(msg("journal.notes", "Notes"), tag("notes", area(&ui.fields.notes, notes_hint, Area::Notes, p)), p),
        field(msg("journal.pictures", "Pictures"), pictures(ui, Owner::Trade(trade.key.clone()), p), p),
        heading(msg("journal.executions", "Executions"), None, p),
        executions,
        tag("show", btn(msg("journal.show_on_chart", "Show on chart"), Kind::Outline, true, Length::Fill, Some(send(J::ShowOnChart)), p)),
    ]
    .spacing(14)
    .into()
}

fn pictures<'a>(ui: &'a JournalUi, owner: Owner, p: ChartPalette) -> El<'a> {
    let mut thumbs: Vec<El<'a>> = Vec::new();
    for shot in ui.shots(&owner) {
        let picture: El<'a> = match (ui.thumbnails.get(&shot.file), ui.charts.thumbs.get(&shot.file)) {
            (Some(bytes), Some(cache)) if bytes.len() == 96 * 64 * 3 => charts::thumbnail(bytes, cache),
            _ => container(small(shot.name.as_str(), p.text_muted)).center(Length::Fill).padding(4).clip(true).into(),
        };
        let open = button(picture)
            .width(96)
            .height(64)
            .padding(0)
            .style(face(p, None, p.text, p.border, 6.0))
            .shape(iced::mouse::Interaction::ZoomIn)
            .on_press(send(J::OpenPicture(shot.file.clone())));
        let remove = button(container(t("×", 12.0, 18.0, Color::WHITE)).center(Length::Fill))
            .width(18)
            .height(18)
            .padding(0)
            .style(|_, _| button::Style {
                background: Some(Background::Color(Color::from_rgba8(0, 0, 0, 0.6))),
                border: Border { radius: 4.0.into(), ..Default::default() },
                ..Default::default()
            })
            .on_press(send(J::RemovePicture(owner.clone(), shot.file.clone())));
        thumbs.push(stack![hover(open, shot.name.clone(), p), container(remove).width(96).align_right(96).padding(3)].into());
    }
    let add = btn(msg("journal.add_picture", "Add picture"), Kind::Outline, false, Length::Shrink, Some(send(J::AddPicture(owner))), p);
    let hint = small(msg("journal.paste", "or paste / drop an image"), p.text_muted);
    let actions = row![tag("add-picture", add), hint].spacing(8).align_y(Alignment::Center);
    if thumbs.is_empty() {
        return actions.into();
    }
    let mut grid = Column::new().spacing(8);
    let mut line = Row::new().spacing(8);
    for (i, thumb) in thumbs.into_iter().enumerate() {
        if i > 0 && i % 2 == 0 {
            grid = grid.push(std::mem::replace(&mut line, Row::new().spacing(8)));
        }
        line = line.push(thumb);
    }
    grid.push(line).push(actions).into()
}

// ---- Calendar ----

/// Where the month's grid starts on a page `height` high: its height, and the number of weeks.
pub fn month_shape(month: &str, height: f32) -> (usize, usize, f32) {
    let first = time::parse_date_key(&format!("{month}-01")).unwrap_or(0);
    let next = zentra_journal::pages::shift_month(month, 1).and_then(|m| time::parse_date_key(&format!("{m}-01"))).unwrap_or(first + 30);
    // Weeks start on Sunday here; `weekday` counts from Monday.
    let lead = ((time::weekday(first) + 1) % 7) as usize;
    let weeks = (lead + (next - first) as usize).div_ceil(7);
    let grid = (height - 112.0 - 16.0 - 104.0).max(26.0 + 65.0 * weeks as f32);
    (lead, weeks, grid)
}

fn calendar<'a>(app: &'a App, size: Size, p: ChartPalette) -> El<'a> {
    let side = day_side(app, p);
    page(size, |s| month_work(app, s, size.width < NARROW, p), side, RAIL, p)
}

fn month_work<'a>(app: &'a App, size: Size, narrow: bool, p: ChartPalette) -> El<'a> {
    let ui = &app.journal;
    let zone = app.journal_zone();
    let w = size.width;
    let Some(month) = &ui.data.month else { return Space::new().into() };
    let first = time::parse_date_key(&format!("{}-01", ui.month)).unwrap_or(0);
    let (year, number, _) = time::civil_from_days(first);
    let name = format!("{} {year}", time::MONTHS[(number - 1) as usize]);
    let (lead, weeks, grid_h) = month_shape(&ui.month, size.height);
    let header = row![
        tag("month", container(t(name, 16.0, 24.0, p.bright).font(semibold())).width(Length::Fill)),
        tag("today", btn(msg("journal.today", "Today"), Kind::Outline, false, Length::Shrink, Some(send(J::Today)), p)),
        tag("previous", icon_btn(&glyphs::LEFT, msg("journal.previous_month", "Previous month"), Some(send(J::Month(-1))), p)),
        tag("next", icon_btn(&glyphs::RIGHT, msg("journal.next_month", "Next month"), Some(send(J::Month(1))), p)),
    ]
    .spacing(8)
    .align_y(Alignment::Center);
    let s = &ui.data.month_stats;
    let list = vec![
        figure(msg("journal.net", "Net"), fmt::signed(s.net), tone(p, s.net, p.bright)),
        figure(msg("journal.green_days", "Green days"), of(month.green_days, month.trading_days), p.bright),
        figure(msg("journal.win", "Win"), fmt::pct(s.win_rate), p.bright),
        figure(msg("journal.trades", "Trades"), s.trades.to_string(), p.bright),
        figure(msg("journal.best_day", "Best day"), s.best_day.as_ref().map_or_else(|| "—".to_string(), |d| fmt::signed(d.1)), p.bright),
    ];

    let cell_w = (w - 40.0 - 8.0) / 7.0;
    let cell_h = (grid_h - 26.0) / weeks as f32 - 1.0;
    let mix = |c: Color| Color {
        r: p.bg.r + (c.r - p.bg.r) * 0.12,
        g: p.bg.g + (c.g - p.bg.g) * 0.12,
        b: p.bg.b + (c.b - p.bg.b) * 0.12,
        a: 1.0,
    };
    let mut grid = Column::new().spacing(1).padding(1);
    let mut head = Row::new().spacing(1);
    for name in [
        msg("journal.su", "Su"),
        msg("journal.mo", "Mo"),
        msg("journal.tu", "Tu"),
        msg("journal.we", "We"),
        msg("journal.th", "Th"),
        msg("journal.fr", "Fr"),
        msg("journal.sa", "Sa"),
    ] {
        head = head.push(container(small(name, p.text_muted)).width(cell_w).height(24).padding([3, 10]).style(filled(p.bg)));
    }
    grid = grid.push(head);
    let today = day_key(app.trading.now(), zone);
    let count_days = zentra_journal::pages::shift_month(&ui.month, 1)
        .and_then(|m| time::parse_date_key(&format!("{m}-01")))
        .map_or(30, |next| (next - first) as usize);
    for week in 0..weeks {
        let mut line = Row::new().spacing(1);
        for weekday in 0..7 {
            let slot = week * 7 + weekday;
            let Some(day) = slot.checked_sub(lead).filter(|d| *d < count_days) else {
                line = line.push(container(Space::new()).width(cell_w).height(cell_h).style(filled(p.bg)));
                continue;
            };
            let key = time::date_key(first + day as i64);
            let is_today = key == today;
            let number = t((day + 1).to_string(), 13.0, 18.0, if is_today { p.bright } else { p.text_muted });
            let number = if is_today { number.font(semibold()) } else { number };
            let data = month.days.get(&key);
            let mut inner = column![tag(format!("date:{}", day + 1), number), Space::new().height(Length::Fill)];
            let mut fill = p.bg;
            if let Some(d) = data {
                if let Some(value) = &d.value {
                    inner = inner.push(tag(format!("value:{}", day + 1), t(value.as_str(), 15.0, 20.0, tone(p, d.net, p.bright)).font(semibold())));
                    if d.net != 0.0 {
                        fill = mix(if d.net > 0.0 { p.bull } else { p.bear });
                    }
                    let summary = month.trades.iter().filter(|t| day_key(t.closed_at, zone) == key);
                    let (all, wins) = summary.fold((0usize, 0usize), |a, t| (a.0 + 1, a.1 + usize::from(t.net > 0.0)));
                    let rate = (wins as f64 / all.max(1) as f64 * 100.0).round();
                    inner = inner.push(small(format!("{} · {rate}%", trades_count(all)), p.text_muted));
                } else {
                    inner = inner.push(small(msg("journal.note", "Note"), p.text_muted));
                }
            }
            let chosen = key == ui.day;
            let cell = button(inner.width(Length::Fill).height(Length::Fill))
                .width(cell_w)
                .height(cell_h)
                .padding([6, 10])
                .style(move |_, status| button::Style {
                    background: Some(Background::Color(if status == button::Status::Hovered && !chosen { with_over(fill, p) } else { fill })),
                    border: Border { color: if chosen { p.accent } else { Color::TRANSPARENT }, width: if chosen { 1.0 } else { 0.0 }, radius: 0.0.into() },
                    text_color: p.text,
                    ..Default::default()
                })
                .on_press(send(J::Day(key)));
            line = line.push(tag(format!("day:{}", day + 1), cell));
        }
        grid = grid.push(line);
    }
    let grid = container(grid).style(filled(p.border));

    let mut week_list: Vec<El<'a>> = Vec::new();
    for (i, week) in month.weeks.iter().enumerate() {
        let from = time::parse_date_key(&week.monday).map_or(String::new(), |d| {
            let (_, m, d) = time::civil_from_days(d);
            format!("{d} {}", time::short_month(m))
        });
        let title = msg("journal.week", "Week {n} · from {date}").replace("{n}", &(i + 1).to_string()).replace("{date}", &from);
        let days = count(week.days as usize, "journal.count.day", "{} day", "journal.count.days", "{} days");
        let summary = format!("{days} · {}", msg("journal.count.trades", "{} trades").replace("{}", &week.trades.to_string()));
        week_list.push(
            column![
                row![small(title, p.text_muted), t(fmt::signed(week.net), 13.0, 19.5, tone(p, week.net, p.bright)).font(semibold())].spacing(10).align_y(Alignment::Center),
                small(summary, p.text_muted),
            ]
            .into(),
        );
    }
    let weeks_row: El<'a> = if week_list.is_empty() {
        small(msg("journal.month.none", "No trades this month."), p.text_muted).into()
    } else {
        Row::with_children(week_list).spacing(32).wrap().vertical_spacing(8).into()
    };
    let all = column![
        container(header).padding(Padding { top: 10.0, left: 20.0, right: 20.0, bottom: 0.0 }).height(40),
        container(figures("month", list, 40.0, w - 40.0, p)).padding([14, 20]),
        tag("grid", row![Space::new().width(20), grid]),
        Space::new().height(16),
        hline(p.border),
        container(column![heading(msg("journal.weeks", "Weeks"), None, p), weeks_row].spacing(10))
            .padding(Padding { top: 10.0, left: 20.0, right: 20.0, bottom: 18.0 })
            .width(w),
    ]
    .width(w);
    if narrow { all.into() } else { scroll(all, p).width(w).height(size.height).into() }
}

/// A tinted day under the pointer.
fn with_over(fill: Color, p: ChartPalette) -> Color {
    Color { r: fill.r + (p.bright.r - fill.r) * 0.05, g: fill.g + (p.bright.g - fill.g) * 0.05, b: fill.b + (p.bright.b - fill.b) * 0.05, a: 1.0 }
}

fn day_side<'a>(app: &'a App, p: ChartPalette) -> El<'a> {
    let ui = &app.journal;
    let zone = app.journal_zone();
    let s = &ui.data.day_stats;
    let mine = &ui.data.day;
    let total = (!mine.is_empty()).then(|| t(fmt::signed(s.net), 13.0, 19.5, tone(p, s.net, p.bright)).font(semibold()).into());
    let mut top = column![tag("day-name", heading(fmt::long_day(&ui.day), total, p))].spacing(10);
    if mine.is_empty() {
        top = top.push(tag("day-none", small(msg("journal.day.none", "No trades closed this day."), p.text_muted)));
    } else {
        let list = vec![
            figure(msg("journal.trades", "Trades"), s.trades.to_string(), p.bright),
            figure(msg("journal.win", "Win"), fmt::pct(s.win_rate), p.bright),
            figure("PF", fmt::ratio(s.profit_factor), p.bright),
        ];
        top = top.push(figures("day", list, 24.0, RAIL - 33.0, p));
        let mut rows = Column::new();
        for &i in mine {
            if let Some(trade) = ui.trades.get(i) {
                let r = trade.r.map_or(String::new(), |_| format!(" · {}", fmt::rr(trade.r, true)));
                rows = rows.push(trade_row(trade, format!("{}{r}", fmt::clock(trade.closed_at, zone)), p));
            }
        }
        top = top.push(container(rows).padding(Padding { left: -8.0, right: -8.0, ..Padding::ZERO }));
        if mine.len() > 1 {
            top = top.push(charts::day_curve(&ui.data.day_curve, Size::new(RAIL - 33.0, 120.0), zone, p));
        }
    }
    let notes = column![
        field(msg("journal.plan", "Plan"), tag("plan", area(&ui.fields.plan, msg("journal.plan.hint", "Bias, levels, what you wait for."), Area::Plan, p)), p),
        field(msg("journal.review", "Day review"), tag("day-review", area(&ui.fields.review, msg("journal.review.hint", "How the day went, what to keep, what to drop."), Area::Review, p)), p),
        field(msg("journal.pictures", "Pictures"), pictures(ui, Owner::Day(ui.day.clone()), p), p),
    ]
    .spacing(8);
    column![sync_line(ui, true, p), top, column![hline(p.border), container(notes).padding(Padding { top: 12.0, ..Padding::ZERO })]].spacing(14).into()
}

// ---- Reports ----

pub const GROUP_HEAD: f32 = 28.5;
const GROUP_ROW: f32 = 32.0;
const GROUP_GAP: f32 = 30.0;

/// Which column each group goes in: the lowest height at which they pack into `columns` in order.
pub fn pack(heights: &[f32], columns: usize) -> Vec<usize> {
    let fill = |limit: f32| {
        let (mut column, mut used) = (0, 0.0);
        heights
            .iter()
            .map(|h| {
                if used > 0.0 && used + h > limit {
                    column += 1;
                    used = 0.0;
                }
                used += h;
                column
            })
            .collect::<Vec<usize>>()
    };
    let (mut low, mut high) = (0.0f32, heights.iter().sum::<f32>());
    for _ in 0..32 {
        let mid = (low + high) / 2.0;
        if fill(mid).last().is_some_and(|c| *c >= columns) { low = mid } else { high = mid }
    }
    fill(high)
}

fn group_names() -> [&'static str; 8] {
    [
        msg("journal.col.symbol", "Symbol"),
        msg("journal.col.side", "Side"),
        msg("journal.weekday", "Weekday"),
        msg("journal.hour", "Hour opened"),
        msg("journal.col.held", "Held"),
        msg("journal.col.setup", "Setup"),
        msg("journal.tag", "Tag"),
        msg("journal.mistake", "Mistake"),
    ]
}

fn reports<'a>(app: &'a App, size: Size, p: ChartPalette) -> El<'a> {
    let ui = &app.journal;
    let w = size.width;
    let switch = controls::switch(ui.as_table, Some(send(J::AsTable(!ui.as_table))), p);
    let toolbar = row![
        tag("switch", switch),
        t(msg("journal.table", "Table"), 13.0, 19.5, p.text),
        Space::new().width(Length::Fill),
        sync_line(ui, false, p),
    ]
    .spacing(8)
    .align_y(Alignment::Center);
    let bar = container(toolbar).width(w).height(42).center_y(42).padding([0, 14]);
    if ui.trades.is_empty() {
        let body = empty(
            msg("journal.reports.empty", "Nothing to report yet"),
            msg("journal.reports.empty.body", "Reports group the account's closed trades."),
            p,
        );
        return column![bar, hline(p.border), body].width(w).height(size.height).into();
    }
    let inner = w - 48.0;
    let columns = (((inner + 56.0) / (340.0 + 56.0)) as usize).clamp(1, 3);
    let column_w = (inner - 56.0 * (columns as f32 - 1.0)) / columns as f32;
    let names = group_names();
    let heights: Vec<f32> = ui
        .data
        .groups
        .iter()
        .map(|rows| {
            let body = if rows.is_empty() { 28.0 } else { rows.len() as f32 * if ui.as_table { ROW } else { GROUP_ROW } };
            GROUP_HEAD + body + GROUP_GAP
        })
        .collect();
    let place = pack(&heights, columns);
    let mut stacks: Vec<Column<'a, Message>> = (0..columns).map(|_| Column::new().width(column_w)).collect();
    for (i, rows) in ui.data.groups.iter().enumerate().take(DIMENSIONS.len()) {
        let group = if ui.as_table { group_table(ui, i, names[i], column_w, p) } else { group_bars(i, names[i], rows, column_w, p) };
        let column = std::mem::replace(&mut stacks[place[i]], Column::new());
        stacks[place[i]] = column.push(tag(format!("group:{i}"), group)).push(Space::new().height(GROUP_GAP));
    }
    let body = Row::with_children(stacks.into_iter().map(Element::from)).spacing(56).padding([16, 24]);
    column![bar, hline(p.border), scroll(body, p).width(w).height(size.height - 43.0)].into()
}

fn hint<'a>(name: &str, width: f32, p: ChartPalette) -> El<'a> {
    let label = msg("journal.group.none", "No {} yet. Add one when you review a trade.").replace("{}", &name.to_lowercase());
    container(para(label, p.text_muted)).width(width).padding(Padding { top: 10.0, ..Padding::ZERO }).into()
}

fn right<'a>(content: iced::widget::Text<'a>, width: f32) -> El<'a> {
    container(content).width(width).align_x(Alignment::End).into()
}

fn group_bars<'a>(i: usize, name: &'static str, rows: &[zentra_journal::BreakdownRow], width: f32, p: ChartPalette) -> El<'a> {
    let head = row![
        tag(format!("name:{i}"), container(t(name, 13.0, 19.5, p.bright).font(semibold())).width(width - 144.0)),
        tag(format!("net-head:{i}"), right(t(msg("journal.net", "Net"), 13.0, 19.5, p.text_muted), 80.0)),
        right(t(msg("journal.win", "Win"), 13.0, 19.5, p.text_muted), 40.0),
    ]
    .spacing(12);
    let mut group = column![container(head).height(27.5), hline(p.border)].width(width);
    if rows.is_empty() {
        return group.push(hint(name, width, p)).into();
    }
    let bar_w = width - 88.0 - 80.0 - 40.0 - 36.0;
    for (n, (r, (left, w))) in rows.iter().zip(zentra_journal::pages::group_bars(rows)).enumerate() {
        let color = if r.net > 0.0 { p.bull } else if r.net < 0.0 { p.bear } else { p.text_muted };
        let bar = container(Space::new().width((w as f32 / 100.0 * bar_w).max(1.0)).height(10)).style(move |_| container::Style {
            background: Some(color.into()),
            border: Border { radius: 2.0.into(), ..Default::default() },
            ..Default::default()
        });
        // The middle line, with the bar on its side of it.
        let middle = row![Space::new().width(bar_w / 2.0), vline(p.border)];
        let placed = row![Space::new().width(left as f32 / 100.0 * bar_w), tag(format!("bar:{i}:{n}"), bar)];
        let track = stack![middle, container(placed).height(GROUP_ROW).center_y(GROUP_ROW)].width(bar_w).height(GROUP_ROW);
        let line = row![
            container(t(r.key.clone(), 13.0, 19.5, p.text)).width(88).clip(true),
            track,
            tag(format!("net:{i}:{n}"), right(t(fmt::signed(r.net), 13.0, 19.5, tone(p, r.net, p.text)), 80.0)),
            right(t(format!("{}%", (f64::from(r.wins) / f64::from(r.trades) * 100.0).round()), 13.0, 19.5, p.text_muted), 40.0),
        ]
        .spacing(12)
        .height(GROUP_ROW)
        .align_y(Alignment::Center);
        let per = msg("journal.group.row", "{key}: {trades}, {avg} per trade")
            .replace("{key}", &r.key)
            .replace("{trades}", &trades_count(r.trades as usize))
            .replace("{avg}", &fmt::signed(r.net / f64::from(r.trades)));
        group = group.push(tag(format!("row:{i}:{n}"), hover(line, per, p)));
    }
    group.into()
}

fn group_table<'a>(ui: &'a JournalUi, i: usize, name: &'static str, width: f32, p: ChartPalette) -> El<'a> {
    let rows = &ui.data.groups[i];
    if rows.is_empty() {
        return column![container(t(name, 13.0, 19.5, p.bright).font(semibold())).height(27.5), hline(p.border), hint(name, width, p)].width(width).into();
    }
    let widths = [width - 250.0, 55.0, 55.0, 80.0, 60.0];
    let names = [name, msg("journal.trades", "Trades"), msg("journal.win", "Win"), msg("journal.net", "Net"), msg("journal.avg", "Avg")];
    let (column, ascending) = ui.report_sort[i];
    let mut head = Row::new();
    for (c, label) in names.into_iter().enumerate() {
        let mut inner = row![t(label, 12.0, 18.0, p.text_muted).font(medium())].spacing(3);
        if column == c + 1 {
            inner = inner.push(t(if ascending { "▲" } else { "▼" }, 9.0, 13.5, p.text_muted));
        }
        let content = table_cell(inner.into(), widths[c], HEAD - 1.0, c > 0);
        head = head.push(button(content).padding(0).style(face(p, None, p.text_muted, Color::TRANSPARENT, 0.0)).on_press(send(J::ReportSort(i, c))));
    }
    let mut order: Vec<&zentra_journal::BreakdownRow> = rows.iter().collect();
    if column > 0 {
        order.sort_by(|a, b| {
            let number = |r: &zentra_journal::BreakdownRow| match column {
                2 => f64::from(r.trades),
                3 => f64::from(r.wins) / f64::from(r.trades),
                4 => r.net,
                _ => r.net / f64::from(r.trades),
            };
            let order = if column == 1 { a.key.cmp(&b.key) } else { number(a).total_cmp(&number(b)) };
            if ascending { order } else { order.reverse() }
        });
    }
    let line = with_alpha(p.text_muted, 0.08);
    let mut table = column![head, hline(line)].width(width);
    for r in order {
        let n = f64::from(r.trades);
        let values = [
            (r.key.clone(), p.text),
            (r.trades.to_string(), p.text),
            (fmt::pct(Some(f64::from(r.wins) / n)), p.text),
            (fmt::signed(r.net), tone(p, r.net, p.text)),
            (fmt::signed(r.net / n), tone(p, r.net, p.text)),
        ];
        let mut cells = Row::new();
        for (c, (value, color)) in values.into_iter().enumerate() {
            cells = cells.push(table_cell(t(value, 13.0, 19.5, color).into(), widths[c], ROW - 1.0, c > 0));
        }
        table = table.push(cells).push(hline(line));
    }
    table.into()
}
