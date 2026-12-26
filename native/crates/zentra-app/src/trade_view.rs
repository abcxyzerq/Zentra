//! The trade panel, the order bar under the chart and the account chip.

use iced::widget::{Column, Row, Space, checkbox, column, container, pin, row, scrollable, stack, text, text_input};
use iced::{Alignment, Color, Element, Length, Padding};
use zentra_chart::{ChartPalette, mix};
use zentra_journal::format::{format_price, money};
use zentra_trading::guard::GuardSettings;
use zentra_trading::paper::Side;
use zentra_trading::replay::BALANCE_PRESETS;
use zentra_trading::route::Op;
use zentra_trading::sizing::Mode;
use zentra_trading::ticket::{self, Kind};

use crate::icons::button::{self, button};
use crate::icons::controls;
use crate::icons::glyphs::{self, glyph};
use crate::i18n::msg;
use crate::state::trade_app::{Field, GuardKey, SIZE_FIELD, Section, TradeMsg, Venue, kind_label};
use crate::state::{App, Menu, Message, RightPanel};
use crate::theme::{chip_button, ghost_button};

fn send(m: TradeMsg) -> Message {
    Message::Trade(m)
}

fn muted<'a>(label: impl text::IntoFragment<'a>, p: ChartPalette) -> iced::widget::Text<'a> {
    text(label).size(11).color(p.text_muted)
}

fn signed(v: f64) -> String {
    format!("{}{}", if v >= 0.0 { "+" } else { "−" }, money(v.abs()))
}

fn pnl_color(v: f64, p: ChartPalette) -> Color {
    if v >= 0.0 { p.bull } else { p.bear }
}

/// What a tab's ticket shows.
struct Form {
    venue: Venue,
    symbol: String,
    side: Side,
    pending: bool,
    kind: Kind,
    mode: Mode,
    size: f64,
    price: f64,
    sl: f64,
    tp: f64,
    entry: f64,
    lots: f64,
    bid: f64,
    ask: f64,
    digits: u32,
    sl_worth: String,
    tp_worth: String,
    rr: Option<f64>,
    error: String,
    armed: Option<(Side, f32)>,
}

fn form(app: &App, tab: &str) -> Form {
    let t = &app.trading;
    let chart = app.symbol_of(tab);
    let ticket = t.ticket(tab);
    // A ticket with work on it stays with its symbol.
    let symbol = ticket.map(|t| t.symbol.clone()).filter(|s| !s.is_empty()).unwrap_or(chart);
    let (snapshot, spec) = app.shown_market(tab, &symbol);
    let fresh = zentra_trading::ticket::Ticket::new(0, zentra_trading::sizing::Sizing::load(None));
    let ticket = ticket.unwrap_or(&fresh);
    let read = ticket.read(snapshot.as_ref(), spec.as_ref());
    let lots = read.sizing.map_or(0.0, |s| s.lots);
    let worth = |exit: f64| {
        let Some(s) = spec.as_ref().filter(|_| exit > 0.0 && read.entry > 0.0) else { return String::new() };
        let distance = ticket::bar_distance(read.entry, exit, s.digits);
        match ticket::exit_text(ticket.side, read.entry, exit, lots, s) {
            Some(money) => format!("{distance} · {money}"),
            None => distance,
        }
    };
    let armed = t.armed(tab).and_then(|(op, left)| match op {
        Op::Place { kind, .. } => Some((kind.side(), left)),
        _ => None,
    });
    Form {
        venue: app.shown_venue(tab),
        symbol,
        side: ticket.side,
        pending: ticket.pending,
        kind: ticket.kind(spec.as_ref()),
        mode: ticket.sizing.mode,
        size: ticket.sizing.value(),
        price: ticket.price,
        sl: ticket.sl,
        tp: ticket.tp,
        entry: read.entry,
        lots,
        bid: spec.as_ref().map_or(0.0, |s| s.bid),
        ask: spec.as_ref().map_or(0.0, |s| s.ask),
        digits: spec.as_ref().map_or(5, |s| s.digits),
        sl_worth: worth(ticket.sl),
        tp_worth: worth(ticket.tp),
        rr: ticket::reward_ratio(read.entry, read.sl, read.tp),
        error: if snapshot.is_some() && spec.is_some() { read.error } else { String::new() },
        armed,
    }
}

fn price_text(v: f64, digits: u32) -> String {
    if v > 0.0 { format!("{v:.*}", digits as usize) } else { String::new() }
}

fn field<'a>(app: &App, tab: &str, which: Field, value: String) -> iced::widget::TextInput<'a, Message> {
    let shown = app.trading.typed(tab, which).map_or(value, str::to_string);
    text_input("", &shown).on_input(move |s| send(TradeMsg::Field(which, s))).size(12).padding(3)
}

pub fn mode_label(mode: Mode) -> &'static str {
    match mode {
        Mode::RiskPercent => msg("trade.size.percent", "Risk %"),
        Mode::RiskMoney => msg("trade.size.money", "Risk amount"),
        Mode::Lots => msg("trade.size.lots", "Lots"),
    }
}

/// The submit button's two lines: what it sends, or the question it asks.
fn submit_label(f: &Form) -> (String, String) {
    let word = if f.side == Side::Buy { msg("trade.buy", "Buy") } else { msg("trade.sell", "Sell") };
    let verb = match f.kind {
        Kind::Market => word.to_string(),
        kind => format!("{word} {}", kind_label(kind)),
    };
    let how = match f.kind {
        Kind::Market => msg("trade.at_market", "at market").to_string(),
        _ if f.entry > 0.0 => format!("@ {}", format_price(f.entry, f.digits as usize)),
        _ => String::new(),
    };
    // Real money and replay are named on the button that trades them.
    let venue = if f.venue == Venue::Demo { String::new() } else { format!("{} · ", f.venue.label()) };
    if f.armed.is_some_and(|a| a.0 == f.side) {
        return (
            format!("{venue}{} {} {}", msg("trade.confirm", "Confirm"), verb.to_lowercase(), f.lots),
            format!("{} {how} · {}", f.symbol, msg("trade.click_again", "click again")),
        );
    }
    let lots = if f.lots > 0.0 { format!(" {} {}", f.lots, msg("trade.lots", "lots")) } else { String::new() };
    (format!("{venue}{verb}{lots}"), format!("{} {how}", f.symbol).trim().to_string())
}

/// Text in a line box of `height`, as the pictures measure it.
fn line_of<'a>(label: impl text::IntoFragment<'a>, size: f32, height: f32) -> iced::widget::Text<'a> {
    text(label).size(size).line_height(text::LineHeight::Absolute(height.into()))
}

fn named<'a>(id: &'static str, content: impl Into<Element<'a, Message>>) -> iced::widget::Container<'a, Message> {
    container(content).id(id)
}

fn edged(fill: Option<Color>, edge: Color, width: f32, radius: f32) -> container::Style {
    container::Style { background: fill.map(Into::into), border: iced::Border { color: edge, width, radius: radius.into() }, ..Default::default() }
}

/// A button whose face is given per pointer state.
fn faced(fill: Option<Color>, over: Option<Color>, ink: Color, edge: Color, width: f32, radius: f32) -> impl Fn(&iced::Theme, button::Status) -> button::Style {
    move |_, status| {
        let fill = if matches!(status, button::Status::Hovered | button::Status::Pressed) { over.or(fill) } else { fill };
        button::Style {
            background: fill.map(Into::into),
            text_color: ink,
            border: iced::Border { color: edge, width, radius: radius.into() },
            ..button::Style::default()
        }
    }
}

/// A number field with no frame of its own.
fn bare<'a>(app: &App, tab: &str, which: Field, value: String, placeholder: &str, p: ChartPalette) -> iced::widget::TextInput<'a, Message> {
    let shown = app.trading.typed(tab, which).map_or(value, str::to_string);
    text_input(placeholder, &shown)
        .on_input(move |s| send(TradeMsg::Field(which, s)))
        .padding(0)
        .style(move |_, _| text_input::Style {
            background: Color::TRANSPARENT.into(),
            border: iced::Border::default(),
            icon: p.text_muted,
            placeholder: mix(p.surface, p.text_muted, 0.45),
            value: p.bright,
            selection: p.selected,
        })
}

fn tiles<'a>(f: &Form, p: ChartPalette) -> Element<'a, Message> {
    let tile = |side: Side, label: &'static str, price: f64| {
        let (candle, ink) = if side == Side::Buy { (p.bull, p.up_text) } else { (p.bear, p.down_text) };
        let chosen = f.side == side;
        let align = if side == Side::Buy { Alignment::End } else { Alignment::Start };
        let shown = if price > 0.0 { format_price(price, f.digits as usize) } else { "—".into() };
        let content = column![line_of(label, 11.0, 15.4), line_of(shown, 13.0, 18.2).font(controls::medium())].align_x(align).width(Length::Fill);
        let edge = if chosen { ink } else { Color { a: 0.4, ..ink } };
        let (fill, over) = (mix(p.surface, candle, 0.14), mix(p.surface, candle, 0.22));
        let (fill, over, edge, width) = match p.halo {
            true if chosen => {
                let ground = if side == Side::Buy { p.buy_bg } else { p.sell_bg };
                (ground, ground, ink.scale_alpha(0.45), 1.0)
            }
            _ => (fill, over, edge, if chosen { 2.0 } else { 1.0 }),
        };
        button(content)
            .width(Length::Fill)
            .height(51.6)
            .padding([9, 11])
            .style(faced(Some(fill), Some(over), ink, edge, width, 6.0))
            .on_press(send(TradeMsg::Side(side)))
    };
    let both = row![tile(Side::Sell, msg("trade.sell", "Sell"), f.bid), tile(Side::Buy, msg("trade.buy", "Buy"), f.ask)].spacing(6);
    let mut layers = stack![both];
    if f.bid > 0.0 {
        let spread = container(line_of(format_price(f.ask - f.bid, f.digits as usize), 10.0, 14.0).color(p.text_muted))
            .padding([2, 6])
            .style(move |_| edged(Some(p.surface), p.border, 1.0, 4.0));
        layers = layers.push(container(spread).center_x(Length::Fill).center_y(51.6));
    }
    named("tp:tiles", layers).into()
}

fn kinds<'a>(f: &Form, p: ChartPalette) -> Element<'a, Message> {
    let cell = |label: &'static str, on: bool, pending: bool| {
        button(container(line_of(label, 12.0, 16.8)).center_x(Length::Fill))
            .width(Length::Fill)
            .height(22.8)
            .padding([3, 0])
            .style(move |t, s| match p.halo && on {
                true => controls::raised(p, 22.8)(t, s),
                false => faced(on.then_some(p.surface), None, if on { p.bright } else { p.text_muted }, Color::TRANSPARENT, 0.0, 4.0)(t, s),
            })
            .on_press(send(TradeMsg::Pending(pending)))
    };
    named("tp:kinds", row![cell(kind_label(Kind::Market), !f.pending, false), cell(msg("trade.pending", "Pending"), f.pending, true)].spacing(4))
        .padding(3)
        .height(28.8)
        .style(move |_| edged(Some(if p.halo { zentra_chart::with_alpha(p.bright, 0.06) } else { p.bg }), p.border, 0.0, 6.0))
        .into()
}

fn price_field<'a>(app: &App, tab: &str, f: &Form, p: ChartPalette) -> Element<'a, Message> {
    let quote = if f.side == Side::Buy { f.ask } else { f.bid };
    let side = if f.side == Side::Buy { msg("trade.ask", "Ask") } else { msg("trade.bid", "Bid") };
    let hint = button(line_of(format!("{side} {}", format_price(quote, f.digits as usize)), 12.0, 16.8))
        .padding(0)
        .style(faced(None, None, p.text_muted, Color::TRANSPARENT, 0.0, 0.0))
        .on_press(send(TradeMsg::Field(Field::Price, price_text(quote, f.digits))));
    let head = row![line_of(msg("trade.price", "Price"), 12.0, 16.8).color(p.text_muted), Space::new().width(Length::Fill), hint];
    let field = container(bare(app, tab, Field::Price, price_text(f.price, f.digits), "", p).size(13).line_height(text::LineHeight::Absolute(18.2.into())))
        .padding([8, 10])
        .height(34.2)
        .style(move |_| edged(Some(p.bg), p.border, 1.0, 6.0));
    column![head, field].spacing(7).into()
}

fn sizing<'a>(app: &App, tab: &str, f: &Form, currency: &str, p: ChartPalette) -> Element<'a, Message> {
    let open = app.trading.size_menu;
    let ink = if open { p.accent } else { p.bright };
    let mode = button(
        row![line_of(mode_label(f.mode), 12.0, 16.8).font(controls::medium()), glyph(&glyphs::CHEVRON, 12.0, p.text_muted)]
            .spacing(4)
            .align_y(Alignment::Center),
    )
    .padding(0)
    .height(16.8)
    .style(faced(None, None, ink, Color::TRANSPARENT, 0.0, 0.0))
    .on_press(send(TradeMsg::SizeMenu(!open)));
    let shown = app.trading.typed(tab, Field::Size).map_or_else(|| f.size.to_string(), str::to_string);
    let width = controls::text_width(&shown, 22.0).max(12.0) + 4.0;
    let unit = match f.mode {
        Mode::RiskPercent => "%".to_string(),
        Mode::RiskMoney => currency.to_string(),
        Mode::Lots => msg("trade.lots", "lots").to_string(),
    };
    let value = row![
        bare(app, tab, Field::Size, f.size.to_string(), "", p).size(22).line_height(text::LineHeight::Absolute(27.5.into())).font(controls::medium()).width(width),
        line_of(unit, 13.0, 18.2).color(p.text_muted),
    ]
    .spacing(4)
    .align_y(Alignment::Center)
    .height(27.5);
    let mut chips = Row::new().spacing(4);
    for &v in &app.trading.display.sizes[f.mode as usize] {
        let on = v == f.size;
        let label = if f.mode == Mode::RiskPercent { format!("{v}%") } else { v.to_string() };
        chips = chips.push(
            button(line_of(label, 11.0, 15.4))
                .height(23.4)
                .padding([4, 10])
                .style(faced(
                    on.then_some(Color { a: 0.1, ..p.bright }),
                    Some(Color { a: if on { 0.1 } else { 0.05 }, ..p.bright }),
                    if on { p.bright } else { p.text },
                    if on { Color::TRANSPARENT } else { p.border },
                    1.0,
                    6.0,
                ))
                .on_press(send(TradeMsg::Preset(v))),
        );
    }
    let body = column![mode, Space::new().height(2), value, Space::new().height(6), chips.wrap().vertical_spacing(4)];
    named("tp:size", body).padding(11).width(Length::Fill).style(move |_| edged(None, p.border, 1.0, 6.0)).into()
}

fn exits<'a>(app: &App, tab: &str, f: &Form, p: ChartPalette) -> Element<'a, Message> {
    let exit = |which: Field, label: &'static str, ink: Color, value: f64, worth: String| {
        let none = msg("trade.none", "None");
        let body = column![
            line_of(label, 11.0, 15.4).color(ink),
            bare(app, tab, which, price_text(value, f.digits), none, p).size(13).line_height(text::LineHeight::Absolute(18.2.into())).font(controls::medium()),
            line_of(worth, 11.0, 15.0).color(p.text_muted).wrapping(text::Wrapping::None),
        ];
        container(body).padding([9, 11]).width(Length::Fill).height(66.6).clip(true).style(move |_| edged(None, p.border, 1.0, 6.0))
    };
    named(
        "tp:exits",
        row![exit(Field::Sl, "SL", p.down_text, f.sl, f.sl_worth.clone()), exit(Field::Tp, "TP", p.up_text, f.tp, f.tp_worth.clone())].spacing(6),
    )
    .into()
}

/// The bar that empties while a confirmation waits.
fn drain<'a>(left: f32, color: Color, height: f32) -> Element<'a, Message> {
    let filled = (left.clamp(0.0, 1.0) * 1000.0) as u16;
    row![
        container(Space::new().height(height)).width(Length::FillPortion(filled.max(1))).style(move |_| edged(Some(color), color, 0.0, 0.0)),
        Space::new().width(Length::FillPortion(1000 - filled.min(999))),
    ]
    .into()
}

/// The ground and the words of the button that sends the order.
fn big_button(side: Side, p: ChartPalette) -> (Color, Color) {
    let dark = zentra_chart::ink_on(p.bg) == Color::WHITE;
    match (p.halo, side) {
        (false, Side::Buy) => (p.buy_bg, p.buy_fg),
        (false, Side::Sell) => (p.sell_bg, p.sell_fg),
        (true, Side::Buy) if dark => (p.bull, p.bg),
        (true, Side::Buy) => (p.up_text, Color::WHITE),
        (true, Side::Sell) => (if dark { p.bear } else { p.down_text }, Color::WHITE),
    }
}

fn submit<'a>(f: &Form, p: ChartPalette) -> Element<'a, Message> {
    let (fill, ink) = big_button(f.side, p);
    let ready = f.venue != Venue::Offline && f.error.is_empty();
    // Halo's inks are made for the full fill: a dimmed one hides them, so it goes neutral.
    let (fill, ink, dim) = match (ready, p.halo) {
        (true, _) => (fill, ink, 1.0),
        (false, true) => (zentra_chart::with_alpha(p.bright, 0.08), p.text_muted, 1.0),
        (false, false) => (fill, ink, 0.45),
    };
    let (main, small) = submit_label(f);
    let face = column![
        line_of(main, 13.0, 18.2).font(controls::medium()).color(ink.scale_alpha(dim)),
        line_of(small, 11.0, 15.4).color(ink.scale_alpha(0.85 * dim)),
    ]
    .align_x(Alignment::Center);
    let face = button(container(face).center(Length::Fill))
        .width(Length::Fill)
        .height(53.6)
        .padding(0)
        .style(faced(Some(fill.scale_alpha(dim)), ready.then(|| mix(fill, p.bright, 0.06)), ink, Color::TRANSPARENT, 0.0, 6.0))
        .on_press_maybe(ready.then(|| send(TradeMsg::Submit)));
    let mut layers = stack![face];
    if let Some((_, left)) = f.armed {
        layers = layers.push(container(drain(left, ink.scale_alpha(0.75), 3.0)).height(53.6).align_y(Alignment::End));
    }
    // Nothing to send yet: the pointer says so.
    let shape = if ready { iced::mouse::Interaction::Pointer } else { iced::mouse::Interaction::NotAllowed };
    named("tp:submit", iced::widget::mouse_area(layers).interaction(shape)).into()
}

fn ticket_form<'a>(app: &'a App, tab: &str, currency: &str, p: ChartPalette) -> Column<'a, Message> {
    let f = form(app, tab);
    let mut out = column![tiles(&f, p), kinds(&f, p)].spacing(10);
    if f.pending {
        out = out.push(price_field(app, tab, &f, p));
    }
    out = out.push(sizing(app, tab, &f, currency, p)).push(exits(app, tab, &f, p));
    if let Some(rr) = f.rr {
        out = out.push(line_of(format!("{rr}R"), 12.0, 16.8).color(p.text_muted));
    }
    if !f.error.is_empty() {
        let dot = container(Space::new().width(6).height(6)).style(move |_| edged(Some(p.down_text), p.down_text, 0.0, 3.0));
        let why = line_of(crate::i18n::reason(&f.error), 11.5, 16.1).color(p.down_text).width(Length::Fill);
        out = out.push(named("tp:msg", row![container(dot).padding(Padding { top: 5.0, ..Padding::ZERO }), why].spacing(6)));
    }
    out = out.push(submit(&f, p));
    if let Some(status) = app.trading.status.get(tab) {
        out = out.push(text(crate::i18n::reason(&status.text)).size(12).color(if status.bad { p.down_text } else { p.up_text }));
    }
    out
}

fn tag<'a>(label: String, buy: bool, p: ChartPalette) -> Element<'a, Message> {
    let (candle, ink) = if buy { (p.bull, p.up_text) } else { (p.bear, p.down_text) };
    container(line_of(label.to_uppercase(), 11.0, 15.4).color(ink))
        .padding([1, 6])
        .style(move |_| edged(Some(mix(p.surface, candle, 0.14)), candle, 0.0, 4.0))
        .into()
}

/// The × of a row; once armed it asks, and drains.
fn row_close<'a>(asked: Option<f32>, question: &'static str, message: TradeMsg, p: ChartPalette) -> Element<'a, Message> {
    let armed = asked.is_some();
    let label = if armed { line_of(question, 11.0, 15.4).font(controls::semibold()) } else { line_of("×", 15.0, 16.0) };
    let face = button(container(label).center_x(Length::Shrink).center_y(24))
        .height(24)
        .padding([0, if armed { 5 } else { 8 }])
        .style(faced(
            armed.then_some(Color { a: 0.18, ..p.down_text }),
            Some(Color { a: if armed { 0.18 } else { 0.06 }, ..if armed { p.down_text } else { p.bright } }),
            if armed { p.down_text } else { p.text_muted },
            if armed { p.down_text } else { Color::TRANSPARENT },
            1.0,
            6.0,
        ))
        .on_press(send(message));
    match asked {
        Some(left) => column![face, container(drain(left, p.down_text, 2.0)).width(48)].into(),
        None => face.into(),
    }
}

fn item<'a>(id: &'static str, side: Element<'a, Message>, title: String, sub: String, figure: Element<'a, Message>, close: Element<'a, Message>, p: ChartPalette) -> Element<'a, Message> {
    let words = column![
        line_of(title, 13.0, 18.2).color(p.bright).wrapping(text::Wrapping::None),
        line_of(sub, 11.0, 15.4).color(p.text_muted).wrapping(text::Wrapping::None),
    ]
    .width(Length::Fill)
    .clip(true);
    let line = row![side, words, figure, close].spacing(8).align_y(Alignment::Center);
    named(id, line)
        .padding(Padding { top: 7.0, right: 5.0, bottom: 7.0, left: 9.0 })
        .height(47.6)
        .style(move |_| edged(None, p.border, 1.0, 6.0))
        .into()
}

/// The open positions or the waiting orders, each with its two-press button.
fn lists<'a>(app: &'a App, tab: &str, p: ChartPalette) -> Column<'a, Message> {
    let (snapshot, _) = app.market(tab, &app.symbol_of(tab));
    let (positions, orders) = snapshot.map(|s| (s.positions, s.orders)).unwrap_or_default();
    let on_orders = app.trading.list_orders;
    let tab_of = |label: &'static str, count: usize, orders: bool| {
        let on = on_orders == orders;
        let label = if count > 0 { format!("{label} {count}") } else { label.to_string() };
        let width = (controls::text_width(&label, 12.0) + 1.0).ceil();
        let under = container(Space::new().width(width).height(2)).style(move |_| edged(on.then_some(p.bright), p.bright, 0.0, 0.0));
        button(column![container(line_of(label, 12.0, 16.8)).height(22.8), under])
            .padding(0)
            .style(faced(None, None, if on { p.bright } else { p.text_muted }, Color::TRANSPARENT, 0.0, 0.0))
            .on_press(send(TradeMsg::List(orders)))
    };
    let tabs = row![tab_of(msg("trade.positions", "Positions"), positions.len(), false), tab_of(msg("trade.orders", "Orders"), orders.len(), true)].spacing(12);
    let rule = column![Space::new().height(23.8), crate::theme::rule(p)];
    let mut list = Column::new().spacing(4);
    let armed = app.trading.armed(tab).map(|(op, left)| (op.clone(), left));
    let stops = |sl: f64, tp: f64, digits: u32| {
        [("SL", sl), ("TP", tp)].iter().filter(|x| x.1 > 0.0).map(|x| format!("{} {}", x.0, format_price(x.1, digits as usize))).collect::<Vec<_>>()
    };
    if !on_orders {
        for pos in &positions {
            let asked = armed.as_ref().filter(|a| matches!(a.0, Op::Close { ticket } if ticket == pos.ticket)).map(|a| a.1);
            let gain = pos.profit + pos.swap;
            let buy = pos.side.to_string().eq("buy");
            let mut sub = vec![format_price(pos.price, pos.digits as usize)];
            sub.extend(stops(pos.sl, pos.tp, pos.digits));
            list = list.push(item(
                "tp:item",
                tag(pos.side.to_string(), buy, p),
                format!("{} {}", pos.symbol, pos.volume),
                sub.join(" · "),
                line_of(signed(gain), 13.0, 18.2).font(controls::medium()).color(if gain >= 0.0 { p.up_text } else { p.down_text }).into(),
                row_close(asked, msg("trade.line.close", "Close?"), TradeMsg::Close(pos.ticket), p),
                p,
            ));
        }
    } else {
        for order in &orders {
            let asked = armed.as_ref().filter(|a| matches!(a.0, Op::Cancel { ticket } if ticket == order.ticket)).map(|a| a.1);
            let kind = order.kind.to_string().replacen('_', " ", 1);
            let sub = stops(order.sl, order.tp, order.digits);
            let sub = if sub.is_empty() { msg("trade.no_stops", "No SL or TP").to_string() } else { sub.join(" · ") };
            list = list.push(item(
                "tp:item",
                tag(kind.clone(), kind.starts_with("buy"), p),
                format!("{} {}", order.symbol, order.volume),
                sub,
                line_of(format_price(order.price, order.digits as usize), 13.0, 18.2).font(controls::medium()).into(),
                row_close(asked, msg("trade.line.cancel", "Cancel?"), TradeMsg::Cancel(order.ticket), p),
                p,
            ));
        }
    }
    let empty = if on_orders { orders.is_empty() } else { positions.is_empty() };
    if empty {
        let words = if on_orders { msg("trade.no_orders", "No pending orders") } else { msg("trade.no_positions", "No open positions") };
        let words = container(line_of(words, 12.0, 16.8).color(mix(p.surface, p.text_muted, 0.6))).center_x(Length::Fill).center_y(46);
        list = list.push(stack![words, controls::dashed(p.border, 6.0)]);
    }
    column![named("tp:tabs", stack![rule, tabs]).height(24.8), list].spacing(10)
}

fn chevron<'a>(open: bool, color: Color) -> Element<'a, Message> {
    glyph(if open { &glyphs::CHEVRON } else { &glyphs::RIGHT }, 12.0, color)
}

/// A line that folds what is under it.
fn fold<'a>(app: &App, which: Section, title: String, trailing: String, p: ChartPalette) -> Element<'a, Message> {
    let open = app.trading.open_sections.contains(&which);
    let line = row![chevron(open, p.text_muted), line_of(title, 12.0, 16.8), Space::new().width(Length::Fill), line_of(trailing, 11.0, 15.4)]
        .spacing(4)
        .align_y(Alignment::Center);
    button(line)
        .width(Length::Fill)
        .padding(0)
        .style(faced(None, None, p.text_muted, Color::TRANSPARENT, 0.0, 0.0))
        .on_press(send(TradeMsg::ToggleSection(which)))
        .into()
}

/// The words before and after a guard's number.
fn guard_words(key: GuardKey) -> (&'static str, &'static str) {
    match key {
        GuardKey::News => (msg("guard.news.before", "No orders within"), msg("guard.news.after", "min of high-impact news")),
        GuardKey::DailyLoss => (msg("guard.daily.before", "Stop at a daily loss of"), msg("guard.daily.after", "% of the day's start")),
        GuardKey::StopLoss => (msg("guard.stop.before", "Require a stop loss, risk at most"), msg("guard.stop.after", "% a trade")),
        GuardKey::NoHedge => (msg("guard.hedge.before", "No orders against an open trade on the same symbol"), ""),
        GuardKey::MaxOpen => (msg("guard.open.before", "At most"), msg("guard.open.after", "positions and orders open")),
        GuardKey::Rate => (msg("guard.rate.before", "At most"), msg("guard.rate.after", "new orders a minute")),
    }
}

/// How much of the daily loss is used, above the ticket while that guard is on.
fn meter<'a>(label: String, left: String, used: f32, p: ChartPalette) -> Element<'a, Message> {
    let color = match zentra_trading::replay::meter_level(f64::from(used)) {
        "high" => p.down_text,
        "warn" => p.warning,
        _ => p.up_text,
    };
    let head = row![line_of(label, 11.0, 15.4), Space::new().width(Length::Fill), line_of(left, 11.0, 15.4)];
    let fill = (used.clamp(0.0, 1.0) * 1000.0) as u16;
    let bar = row![
        container(Space::new().height(4)).width(Length::FillPortion(fill.max(1))).style(move |_| edged((fill > 0).then_some(color), color, 0.0, 2.0)),
        Space::new().width(Length::FillPortion(1000 - fill.min(999))),
    ];
    column![head, container(bar).style(move |_| edged(Some(p.border), p.border, 0.0, 2.0))].spacing(3).into()
}

fn day_meter<'a>(app: &App, tab: &str, p: ChartPalette) -> Option<Element<'a, Message>> {
    if app.venue(tab) == Venue::Replay {
        return None;
    }
    let account = app.trading.feed.snapshot.as_ref()?.account.clone();
    let g = app.trading.guards(&account.key()).filter(|g| g.daily_loss)?;
    let (reference, _) = app.trading.day.day(&account.key(), app.trading.now())?;
    let budget = reference * g.daily_loss_percent / 100.0;
    if budget <= 0.0 {
        return None;
    }
    let lost = (reference - account.equity).max(0.0);
    let left = format!("{} {}", money((budget - lost).max(0.0)), msg("trade.left", "left"));
    Some(meter(msg("trade.daily_loss", "Daily loss").into(), left, (lost / budget) as f32, p))
}

fn guards<'a>(app: &'a App, tab: &str, p: ChartPalette) -> Column<'a, Message> {
    let mut out = Column::new();
    // Guards belong to the real or demo account; replay has none.
    if app.venue(tab) == Venue::Replay {
        return out;
    }
    let Some(account) = app.trading.feed.snapshot.as_ref().map(|s| s.account.clone()) else { return out };
    let Some(g) = app.trading.guards(&account.key()) else {
        return out.push(text(msg("guard.unreadable", "The guard settings could not be read: orders are refused.")).size(11).color(p.down_text));
    };
    let on = GuardKey::ALL.iter().filter(|k| k.on(&g)).count();
    let count = if on > 0 { format!("{on} {}", msg("guard.on", "on")) } else { String::new() };
    let head = fold(app, Section::Guards, msg("guard.title", "Guards").into(), count, p);
    out = out.push(crate::theme::rule(p)).push(named("tp:guards", head).padding(Padding { top: 10.0, bottom: 2.0, ..Padding::ZERO }));
    if !app.trading.open_sections.contains(&Section::Guards) {
        return out;
    }
    let words = |w: &'static str| line_of(w, 12.0, 15.0).color(p.text_muted);
    for key in GuardKey::ALL {
        let (before, after) = guard_words(key);
        let tick = checkbox(key.on(&g))
            .on_toggle(move |v| send(TradeMsg::Guard(key, v)))
            .size(13)
            .style(move |_, status| {
                let on = matches!(status, iced::widget::checkbox::Status::Active { is_checked: true } | iced::widget::checkbox::Status::Hovered { is_checked: true });
                iced::widget::checkbox::Style {
                    background: if on { p.accent } else { p.text_muted.scale_alpha(0.25) }.into(),
                    icon_color: p.on_fill,
                    border: iced::Border { color: if on { p.accent } else { p.text_muted }, width: 1.0, radius: 3.0.into() },
                    text_color: None,
                }
            });
        let mut line = row![tick, Space::new().width(6), words(before)].align_y(Alignment::Center);
        let mut height = 28.0;
        if let Some(value) = key.value(&g) {
            height = 32.0;
            let shown = app.trading.guard_typed.get(&key).cloned().unwrap_or_else(|| value.to_string());
            let ink = if key.on(&g) { p.bright } else { p.bright.scale_alpha(0.45) };
            let input = text_input("", &shown)
                .on_input(move |s| send(TradeMsg::GuardValue(key, s)))
                .size(12)
                .line_height(text::LineHeight::Absolute(22.0.into()))
                .padding([2, 6])
                .width(46)
                .style(move |_, _| text_input::Style {
                    background: p.bg.into(),
                    border: iced::Border { color: p.border, width: 1.0, radius: 4.0.into() },
                    icon: p.text_muted,
                    placeholder: p.text_muted,
                    value: ink,
                    selection: p.selected,
                });
            line = line.push(Space::new().width(5)).push(input).push(Space::new().width(5)).push(words(after));
        }
        out = out.push(container(line).height(height).center_y(height));
    }
    if g.news && !app.trading.calendar_usable() {
        out = out.push(text(msg("guard.no_calendar", "No news calendar: this version cannot download it, so orders stay blocked.")).size(11).color(p.warning));
    }
    out
}

/// The choices of the sizing mode, over the block.
fn size_list<'a>(mode: Mode, p: ChartPalette) -> Element<'a, Message> {
    let mut list = Column::new();
    for choice in Mode::ALL {
        let on = choice == mode;
        list = list.push(
            button(container(line_of(mode_label(choice), 13.0, 16.0)).center_y(Length::Fill))
                .width(Length::Fill)
                .height(30)
                .padding([0, 10])
                .style(faced(on.then_some(p.bright.scale_alpha(0.16)), Some(if on { p.bright.scale_alpha(0.16) } else { Color { a: 0.06, ..p.bright } }), if on { p.bright } else { p.text }, Color::TRANSPARENT, 0.0, 4.0))
                .on_press(send(TradeMsg::Sizing(choice))),
        );
    }
    let width = Mode::ALL.iter().map(|m| controls::text_width(mode_label(*m), 13.0)).fold(0.0, f32::max) + 28.0;
    iced::widget::opaque(container(list).padding(4).width(width.max(103.0)).style(controls::popup(p, Color::TRANSPARENT, 6.0)))
}

/// The panel's frame: its title line over a scrolling body.
fn framed<'a>(title: &'static str, badge: Element<'a, Message>, body: Element<'a, Message>, width: f32, p: ChartPalette) -> Element<'a, Message> {
    let header = row![
        line_of(title, 14.0, 17.0).font(controls::semibold()).color(p.bright),
        badge,
        Space::new().width(Length::Fill),
        controls::close_button(26.0, Message::ToggleRightPanel(RightPanel::None), p),
    ]
    .spacing(8)
    .align_y(Alignment::Center)
    .padding(Padding { left: 14.0, right: 8.0, ..Padding::ZERO })
    .height(46);
    let inner = column![header, crate::theme::rule(p), scrollable(body).direction(controls::scrollbar()).style(controls::scroll_style(p)).height(Length::Fill)];
    let edge = container(Space::new().width(1).height(Length::Fill)).style(move |_| edged(Some(p.border), p.border, 0.0, 0.0));
    let inner = container(inner).width(Length::Fill).height(Length::Fill);
    container(row![edge, inner])
        .width(width)
        .height(Length::Fill)
        .style(move |_| container::Style { background: Some(p.over(p.surface).into()), text_color: Some(p.text), ..Default::default() })
        .into()
}

fn pill<'a>(label: String, fill: Color, ink: Color) -> Element<'a, Message> {
    container(line_of(label, 11.0, 14.0).color(ink)).padding([2, 8]).style(move |_| edged(Some(fill), fill, 0.0, 4.0)).into()
}

fn venue_badge<'a>(venue: Venue, p: ChartPalette) -> Element<'a, Message> {
    let (fill, ink) = match venue {
        Venue::Real => (mix(p.surface, p.bear, 0.14), p.down_text),
        Venue::Replay => (mix(p.surface, p.warning, 0.14), p.warning),
        Venue::Demo | Venue::Offline => (Color { a: 0.1, ..p.bright }, p.bright),
    };
    pill(venue.label().into(), fill, ink)
}

pub fn panel<'a>(app: &'a App, tab: &str, width: f32, p: ChartPalette) -> Element<'a, Message> {
    let currency = app.market(tab, &app.symbol_of(tab)).0.map(|s| s.account.currency).unwrap_or_default();
    let mut body = Column::new();
    let meter = day_meter(app, tab, p);
    let metered = meter.is_some();
    if let Some(meter) = meter {
        body = body.push(container(meter).padding(Padding { bottom: 10.0, ..Padding::ZERO }));
    }
    body = body
        .push(ticket_form(app, tab, &currency, p))
        .push(Space::new().height(12))
        .push(lists(app, tab, p))
        .push(Space::new().height(12))
        .push(guards(app, tab, p));
    let body = container(body).padding(Padding { top: 22.0, left: 21.0, right: 22.0, bottom: 14.0 });
    let body: Element<'a, Message> = if app.trading.size_menu {
        let f = form(app, tab);
        // Under the mode's line: the tiles, the switch and, when waiting, the price above it.
        let top = 22.0 + 51.6 + 10.0 + 28.8 + 10.0 + if f.pending { 68.0 } else { 0.0 } + if metered { 35.0 } else { 0.0 } + 32.0;
        let away = iced::widget::mouse_area(Space::new().width(Length::Fill).height(Length::Fill)).on_press(send(TradeMsg::SizeMenu(false)));
        stack![body, away, pin(size_list(f.mode, p)).x(34).y(top)].into()
    } else {
        body.into()
    };
    framed(msg("trade.title", "Trade"), venue_badge(app.shown_venue(tab), p), body, width, p)
}

fn signed_tone(v: f64, p: ChartPalette) -> Color {
    if v > 0.0 {
        p.up_text
    } else if v < 0.0 {
        p.down_text
    } else {
        p.bright
    }
}

/// `Dec 19, 09:00`, UTC.
fn when(time_ms: i64) -> String {
    const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    let (_, month, day) = zentra_trading::paper::civil_from_days(time_ms.div_euclid(86_400_000));
    let minutes = time_ms.rem_euclid(86_400_000) / 60_000;
    let month = MONTHS[(month as usize).clamp(1, 12) - 1];
    format!("{month} {day}, {:02}:{:02}", minutes / 60, minutes % 60)
}

/// The demo account of the tab's replay: its figures, limits, closed trades and settings.
pub fn account_panel<'a>(app: &'a App, tab: &str, width: f32, p: ChartPalette) -> Element<'a, Message> {
    let (balance, prop_on) = app.replay_settings_of(tab);
    let session = app.replay_session(tab);
    let live = session.is_some_and(|s| s.live);
    let locked = live && session.is_some_and(|s| !s.untouched());
    let cap = |w: &'static str| line_of(w, 11.0, 15.4).color(p.text_muted);
    let figure = |label: &'static str, value: String, color: Color| -> Element<'a, Message> {
        row![line_of(label, 12.0, 16.8).color(p.text_muted), Space::new().width(Length::Fill), line_of(value, 12.0, 16.8).font(controls::medium()).color(color)]
            .height(24)
            .align_y(Alignment::Center)
            .into()
    };
    let mut body = Column::new().spacing(10);
    let mut badge: Element<'a, Message> = Space::new().into();
    if let Some(s) = session {
        let a = &s.account;
        let snap = a.snapshot().account;
        let st = a.stats();
        let prop = a.prop_status();
        let state = if prop.terminated.is_some() {
            msg("account.closed", "Closed")
        } else if s.live {
            msg("trade.venue.replay", "Replay")
        } else {
            msg("account.ended", "Ended")
        };
        let label = if a.prop { format!("{state} · {}", msg("account.prop_short", "Prop")) } else { state.to_string() };
        badge = if prop.terminated.is_some() { pill(label, mix(p.surface, p.bear, 0.14), p.down_text) } else { pill(label, mix(p.surface, p.bull, 0.14), p.up_text) };
        let mut card = column![].spacing(2);
        // While it replays, the header has the equity.
        if !s.live {
            card = card.push(cap(msg("trade.equity", "Equity"))).push(line_of(format!("{} USD", money(snap.equity)), 24.0, 30.0).font(controls::medium()).color(p.bright));
        }
        let percent = if a.start_balance > 0.0 { st.net_profit / a.start_balance * 100.0 } else { 0.0 };
        card = card.push(line_of(format!("{} ({percent:.2}%)", signed(st.net_profit)), 12.0, 16.8).color(signed_tone(st.net_profit, p)));
        if let Some(why) = &prop.terminated {
            card = card.push(line_of(format!("{}: {}.", msg("account.was_closed", "Account closed"), crate::i18n::reason(why)), 11.5, 16.1).color(p.down_text));
        }
        body = body.push(container(card).padding(12).width(Length::Fill).style(move |_| edged(Some(p.bg), p.border, 0.0, 6.0)));
        let tile = |label: &'static str, value: String, note: String| {
            let value = row![line_of(value, 13.0, 18.2).font(controls::medium()).color(p.bright), line_of(note, 11.0, 15.4).color(p.text_muted)]
                .spacing(4)
                .align_y(Alignment::Center);
            container(column![cap(label), value]).padding([8, 10]).width(Length::Fill).style(move |_| edged(None, p.border, 1.0, 6.0))
        };
        let wins = if st.trades > 0 { format!("{}W · {}L", st.wins, st.losses) } else { String::new() };
        let rate = st.win_rate.map_or("—".into(), |w| format!("{w:.0}%"));
        let factor = st.profit_factor.map_or_else(|| if st.wins > 0 { "∞".into() } else { "—".into() }, |f| format!("{f:.2}"));
        let fall = if st.max_drawdown > 0.0 { money(st.max_drawdown) } else { String::new() };
        body = body.push(
            column![
                row![tile(msg("account.trades", "Trades"), st.trades.to_string(), wins), tile(msg("account.win_rate", "Win rate"), rate, String::new())].spacing(8),
                row![tile(msg("account.pf", "PF"), factor, String::new()), tile(msg("account.drawdown", "Max DD"), format!("{:.1}%", st.max_drawdown_pct), fall)].spacing(8),
            ]
            .spacing(8),
        );
        body = body.push(fold(app, Section::More, msg("account.more", "More").into(), String::new(), p));
        if app.trading.open_sections.contains(&Section::More) {
            let average = |v: Option<f64>| v.map_or("—".to_string(), money);
            body = body.push(column![
                figure(msg("trade.balance", "Balance"), money(snap.balance), p.bright),
                figure(msg("account.free_margin", "Free margin"), money(snap.free_margin), p.bright),
                figure(msg("account.expectancy", "Expectancy"), st.expectancy.map_or("—".into(), signed), signed_tone(st.expectancy.unwrap_or(0.0), p)),
                figure(msg("account.averages", "Avg win / loss"), format!("{} / {}", average(st.average_win), average(st.average_loss.map(|v| -v))), p.bright),
                figure(msg("account.leverage", "Leverage"), format!("1:{}", a.leverage), p.bright),
            ]);
        }
        if a.prop {
            let room = |label: &'static str, floor: f64, span: f64| {
                let left = (snap.equity - floor).max(0.0);
                let used = if span > 0.0 { (1.0 - left / span).clamp(0.0, 1.0) } else { 0.0 };
                meter(label.into(), format!("{} {}", money(left), msg("trade.left", "left")), used as f32, p)
            };
            body = body
                .push(room(msg("account.daily", "Daily loss 5%"), prop.daily_floor, prop.daily_floor / 0.95 - prop.daily_floor))
                .push(room(msg("account.overall", "Overall loss 10%"), prop.overall_floor, a.start_balance - prop.overall_floor));
            if !prop.warnings.is_empty() {
                let count = format!("{} {}", prop.warnings.len(), msg("account.flagged", "flagged"));
                body = body.push(fold(app, Section::Flags, count, String::new(), p));
                if app.trading.open_sections.contains(&Section::Flags) {
                    for w in prop.warnings.iter().rev().take(8) {
                        body = body.push(line_of(format!("{} · {}", when(w.time), crate::i18n::reason(&w.text)), 11.5, 16.1));
                    }
                }
            }
        }
        let title = if a.history.is_empty() {
            msg("account.no_trades", "No closed trades yet").to_string()
        } else {
            format!("{} · {}", msg("account.history", "History"), a.history.len())
        };
        let mut history = column![line_of(title, 11.0, 15.4).color(p.text_muted)].spacing(4);
        // shortcut: the newest 50 only; a virtual list if anyone trades more in one replay.
        for t in a.history.iter().rev().take(50) {
            let reason = match t.reason.as_str() {
                "sl" => "SL",
                "tp" => "TP",
                "limit" => msg("account.reason.limit", "Loss limit"),
                _ => msg("account.reason.close", "Closed"),
            };
            let buy = t.side == Side::Buy;
            let words = column![
                line_of(format!("{} {}", t.symbol, t.volume), 12.0, 16.8).color(p.bright),
                line_of(format!("{reason} · {}", when(t.close_time)), 11.0, 15.4).color(p.text_muted),
            ];
            let line = row![tag(if buy { "buy" } else { "sell" }.to_string(), buy, p), words, Space::new().width(Length::Fill), line_of(signed(t.profit), 12.0, 16.8).font(controls::medium()).color(signed_tone(t.profit, p))]
                .spacing(8)
                .align_y(Alignment::Center);
            history = history.push(container(line).padding([6, 8]).style(move |_| edged(None, p.border, 1.0, 6.0)));
        }
        body = body.push(history);
    } else {
        body = body.push(text(msg("account.start", "Start a bar replay to trade on the demo account.")).size(13).color(p.text_muted));
    }
    if app.market(tab, &app.symbol_of(tab)).1.is_none() && app.trading.feed.snapshot.is_none() {
        body = body.push(text(msg("trade.replay.no_specs", "Connect MetaTrader 5 to trade in replay.")).size(11).color(p.warning));
    }

    // ── the next session's settings: fixed once the session has traded ──
    body = body.push(crate::theme::rule(p)).push(fold(app, Section::Setup, msg("account.setup", "Session settings").into(), String::new(), p));
    if app.trading.open_sections.contains(&Section::Setup) {
        let custom = app.trading.custom_balance.as_deref();
        let chip_of = |label: String, on: bool, message: TradeMsg| {
            button(line_of(label, 11.0, 15.4))
                .padding([4, 9])
                .style(faced(on.then_some(Color { a: 0.1, ..p.bright }), None, if on { p.bright } else { p.text }, if on { Color::TRANSPARENT } else { p.border }, 1.0, 6.0))
                .on_press_maybe((!locked).then(|| send(message)))
        };
        let preset = BALANCE_PRESETS.contains(&balance);
        let mut chips = Row::new().spacing(4);
        for v in BALANCE_PRESETS {
            chips = chips.push(chip_of(format!("{}k", v / 1000.0), custom.is_none() && v == balance, TradeMsg::ReplayBalance(v)));
        }
        let own = custom.is_some() || !preset;
        chips = chips.push(chip_of(msg("account.custom", "Custom").into(), own, TradeMsg::ReplayCustom(balance.to_string())));
        body = body.push(cap(msg("trade.replay.balance", "Starting balance"))).push(chips.wrap());
        if own {
            let shown = custom.map_or_else(|| balance.to_string(), str::to_string);
            let mut input = controls::field("", &shown, |s| send(TradeMsg::ReplayCustom(s)), p).size(12).padding(4).width(100).font(zentra_chart::TABULAR);
            if locked {
                input = text_input("", &shown).size(12).padding(4).width(100);
            }
            body = body.push(row![line_of(msg("account.amount", "Amount (USD)"), 12.0, 16.8), Space::new().width(Length::Fill), input].align_y(Alignment::Center));
        }
        let prop = prop_on;
        body = body.push(
            row![
                line_of(msg("trade.replay.prop", "Prop firm rules"), 12.0, 16.8),
                Space::new().width(Length::Fill),
                controls::switch(prop, (!locked).then(|| send(TradeMsg::ReplayProp(!prop))), p),
            ]
            .align_y(Alignment::Center),
        );
        let note = if locked {
            msg("account.fixed", "Fixed after the first order. Pick a new start bar to change it.")
        } else if live {
            msg("account.restarts", "A change restarts the session until its first order.")
        } else {
            msg("account.next", "Applies to the next replay session.")
        };
        body = body.push(line_of(note, 11.0, 15.4).color(p.text_muted));
    }

    // ── each charted symbol's spread ──
    let symbols = app.tab_symbols(tab);
    if !symbols.is_empty() {
        body = body.push(fold(app, Section::Spread, msg("account.spread", "Spread (points)").into(), String::new(), p));
        if app.trading.open_sections.contains(&Section::Spread) {
            for symbol in symbols {
                let typed = app.replay_spread(tab, &symbol).map_or_else(String::new, |v| v.to_string());
                let hint = app
                    .trading
                    .feed
                    .spec_of(&symbol, app.trading.now())
                    .filter(|s| s.bid > 0.0 && s.ask >= s.bid)
                    .map_or_else(String::new, |s| ((s.ask - s.bid) * 10f64.powi(s.digits as i32)).round().to_string());
                let name = symbol.clone();
                let input = controls::field(&hint, &typed, move |v| send(TradeMsg::ReplaySpread(name.clone(), v)), p).size(12).padding(4).width(80).font(zentra_chart::TABULAR);
                body = body.push(row![text(symbol).size(12), Space::new().width(Length::Fill), input].align_y(Alignment::Center));
            }
            body = body.push(line_of(msg("account.spread_note", "Empty follows the terminal's current spread."), 11.0, 15.4).color(p.text_muted));
        }
    }
    let body = container(body).padding(14).into();
    framed(msg("account.title", "Account"), badge, body, width, p)
}

/// The sizes for a quick choice, and the way to add one or take one away.
fn quick_sizes<'a>(app: &'a App, f: &Form, unit: &'static str, p: ChartPalette) -> Element<'a, Message> {
    let saved = &app.trading.display.sizes[f.mode as usize];
    let edit = app.trading.size_edit.as_deref();
    let mut row = Row::new().spacing(2).align_y(Alignment::Center);
    let chip = |v: f64, chosen: bool| {
        let font = if chosen { zentra_chart::weight(zentra_chart::TABULAR, iced::font::Weight::Semibold) } else { zentra_chart::TABULAR };
        let mut inside = row![text(format!("{v}{unit}")).size(12).font(font)].spacing(3).align_y(Alignment::Center);
        let crossed = edit.is_some() && saved.len() > 1;
        if crossed {
            inside = inside.push(glyph(&glyphs::CROSS, 9.0, p.text_muted));
        }
        // The cross takes its room from the sides: a chip that grew would slide under the pointer.
        button(inside).height(24).padding([4, if crossed { 2 } else { 8 }]).style(chip_button(p, chosen))
    };
    for &v in saved {
        let press = if edit.is_some() { TradeMsg::RemoveSize(v) } else { TradeMsg::Preset(v) };
        row = row.push(chip(v, edit.is_none() && v == f.size).on_press(send(press)));
    }
    let Some(typed) = edit else {
        // The size in use is always on show, also one that is not kept.
        let kept = saved.contains(&f.size) || f.size <= 0.0;
        if !kept {
            row = row.push(chip(f.size, true));
        }
        let start = if kept { String::new() } else { f.size.to_string() };
        let plus = controls::icon_button(&glyphs::PLUS, 24.0, 12.0, p.text_muted, false, Some(send(TradeMsg::SizeEdit(Some(start)))), p);
        return row.push(controls::tip(plus, msg("trade.sizes.edit", "Edit quick sizes"), iced::widget::tooltip::Position::Top, p)).into();
    };
    let field = controls::field(unit, typed, |t| send(TradeMsg::SizeEdit(Some(t))), p).id(SIZE_FIELD).on_submit(send(TradeMsg::SaveSize)).size(12).padding([3, 8]).width(64);
    row.push(field)
        .push(button(text(msg("trade.sizes.add", "Add")).size(12)).height(24).padding([4, 8]).style(chip_button(p, true)).on_press(send(TradeMsg::SaveSize)))
        .push(controls::icon_button(&glyphs::CROSS, 24.0, 10.0, p.text_muted, false, Some(send(TradeMsg::SizeEdit(None))), p))
        .into()
}

/// The order bar docked under the charts.
pub fn order_bar<'a>(app: &'a App, tab: &str, p: ChartPalette) -> Option<Element<'a, Message>> {
    if !app.trading.display.one_click || app.shown_venue(tab) == Venue::Offline {
        return None;
    }
    let f = form(app, tab);
    let unit = if f.mode == Mode::RiskPercent { "%" } else { "" };
    let presets = quick_sizes(app, &f, unit, p);
    let side_button = |side: Side, price: f64| {
        let asked = f.armed.is_some_and(|a| a.0 == side);
        let word = if side == Side::Buy { msg("trade.buy", "Buy") } else { msg("trade.sell", "Sell") };
        let label = match price {
            _ if asked => msg("trade.confirm", "Confirm").to_string(),
            v if v > 0.0 => format!("{word} {}", format_price(v, f.digits as usize)),
            _ => format!("{word} —"),
        };
        let (fill, ink) = if side == Side::Buy { (p.bar_buy, p.bar_buy_fg) } else { (p.bar_sell, p.bar_sell_fg) };
        let label = text(label).size(13).font(zentra_chart::weight(zentra_chart::TABULAR, iced::font::Weight::Semibold));
        let mut face = Row::new().spacing(6).align_y(Alignment::Center);
        if p.halo {
            let dot = if side == Side::Buy { p.bull } else { p.bear };
            face = face.push(container(Space::new().width(6).height(6)).style(move |_| edged(Some(dot), dot, 0.0, 3.0)));
        }
        button(container(face.push(label)).center(Length::Fill))
            .width(112)
            .height(24)
            .padding(0)
            .style(move |_, status| button::Style {
                background: Some(Color { a: if matches!(status, button::Status::Hovered | button::Status::Pressed) { 0.85 } else { 1.0 }, ..fill }.into()),
                text_color: ink,
                border: iced::Border { radius: 5.0.into(), ..Default::default() },
                ..button::Style::default()
            })
            .on_press(send(TradeMsg::Bar(side)))
    };
    let mut bar = Row::new().spacing(4).align_y(Alignment::Center).padding(iced::Padding { left: 6.0, right: 4.0, ..iced::Padding::ZERO }).height(31);
    // Real money and replay are named beside the buttons as well as in the header.
    if f.venue == Venue::Real {
        bar = bar.push(venue_badge(f.venue, p));
    }
    bar = bar.push(presets);
    if f.sl > 0.0 || f.tp > 0.0 || f.armed.is_some() {
        bar = bar.push(text(f.symbol.clone()).size(12));
        for (which, label, value) in [(Field::Sl, "SL", f.sl), (Field::Tp, "TP", f.tp)] {
            let distance = if value > 0.0 && f.entry > 0.0 { ticket::bar_distance(f.entry, value, f.digits) } else { String::new() };
            bar = bar.push(muted(label, p)).push(field(app, tab, which, price_text(value, f.digits)).width(90)).push(muted(distance, p));
        }
        if let Some(rr) = f.rr {
            bar = bar.push(muted(format!("{rr}R"), p));
        }
        bar = bar.push(muted(if f.lots > 0.0 { format!("{} {}", f.lots, msg("trade.lots", "lots")) } else { String::new() }, p));
    }
    bar = bar.push(Space::new().width(Length::Fill)).push(side_button(Side::Sell, f.bid)).push(side_button(Side::Buy, f.ask));
    Some(column![crate::theme::rule(p), container(bar).width(Length::Fill).style(crate::theme::chrome(p))].into())
}

/// The day's result, by the same midnight as the Journal's, once the day's deals are read.
fn today(app: &App, account: &zentra_trading::feed::Account) -> Option<f64> {
    app.trading.day.today(account, app.midnight())
}

pub fn account_chip<'a>(app: &'a App, tab: &str, p: ChartPalette) -> Element<'a, Message> {
    if !app.platform.trades() {
        let content = crate::ui::header::account_text(msg("trade.no_account", "No account"), p.frame_muted.scale_alpha(0.75), None, None);
        return container(content).height(26).padding([6, 8]).into();
    }
    let venue = app.shown_venue(tab);
    let (snapshot, _) = app.shown_market(tab, &app.symbol_of(tab));
    let equity = snapshot.as_ref().map(|s| money(s.account.equity));
    // A theme with a coloured header hides its own green and red there.
    let on_frame = |ink: Color| if zentra_chart::contrast(ink, p.frame) < 3.0 { p.frame_bright } else { ink };
    let day = snapshot
        .as_ref()
        .filter(|_| venue != Venue::Replay)
        .and_then(|s| today(app, &s.account))
        .map(|d| (format!("{} {}", signed(d), msg("trade.today.short", "today")), on_frame(if d >= 0.0 { p.up_text } else { p.down_text })));
    let ink = if venue == Venue::Real { on_frame(p.bear) } else { p.frame_muted.scale_alpha(0.75) };
    let content = crate::ui::header::account_text(venue.label(), ink, equity, day);
    button(content)
        .height(26)
        .padding([6, 8])
        .style(move |t, s| button::Style { text_color: p.frame_muted, ..ghost_button(p, false)(t, s) })
        .on_press(Message::OpenMenu(Menu::Account))
        .into()
}

/// The account popover under the header's account.
pub fn account_menu<'a>(app: &'a App, p: ChartPalette) -> Column<'a, Message> {
    let tab = app.tab_id();
    let venue = app.venue(&tab);
    let (snapshot, _) = app.market(&tab, &app.symbol_of(&tab));
    let Some(s) = snapshot else { return column![muted(venue.label(), p)] };
    let a = &s.account;
    let head = if venue == Venue::Replay { msg("trade.replay.account", "Replay account").to_string() } else { format!("{} · {}", a.server, venue.label()) };
    let entry = |label: &'static str, value: String, color: Color| {
        iced::widget::row![text(label).size(13).color(p.text_muted).width(Length::Fill), text(value).size(13).font(controls::medium()).color(color)]
            .height(26)
            .align_y(iced::Alignment::Center)
    };
    let mut out = column![
        iced::widget::container(text(head).size(13).font(controls::semibold())).height(23),
        entry(msg("trade.balance", "Balance"), format!("{} {}", money(a.balance), a.currency), p.text),
        entry(msg("trade.equity", "Equity"), format!("{} {}", money(a.equity), a.currency), p.text),
        entry(msg("trade.pnl", "P&L"), signed(a.profit), pnl_color(a.profit, p)),
    ];
    if venue != Venue::Replay {
        if let Some(day) = today(app, a) {
            out = out.push(entry(msg("trade.today", "Today"), signed(day), pnl_color(day, p)));
        }
        let g: Option<GuardSettings> = app.trading.guards(&a.key());
        if let Some(((reference, _), g)) = app.trading.day.day(&a.key(), app.trading.now()).zip(g.filter(|g| g.daily_loss)) {
            let left = a.equity - reference * (1.0 - g.daily_loss_percent / 100.0);
            out = out.push(entry(msg("guard.left", "Daily loss left"), money(left.max(0.0)), p.text));
        }
    }
    let zone = app.engine.options.timezone.clone();
    let local = zentra_workspace::time::to_local_input(app.trading.now(), &zone);
    let second = app.trading.now().div_euclid(1000).rem_euclid(60);
    let time = format!("{}:{second:02}  {}", local.split_once('T').map_or("", |t| t.1), zone.rsplit('/').next().unwrap_or("UTC"));
    let clock = button(text(time).size(13).font(controls::medium()))
        .height(24)
        .padding([4, 8])
        .style(controls::face(p, None, p.bright, Color::TRANSPARENT, 6.0))
        .on_press(Message::Dialog(crate::state::dialogs::DialogMsg::OpenChart));
    out.push(
        iced::widget::row![text(msg("trade.clock", "Clock")).size(13).color(p.text_muted).width(Length::Fill), clock]
            .height(26)
            .align_y(iced::Alignment::Center),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_big_button_reads_in_both_shades_of_halo() {
        for id in ["halo-dark", "halo-light"] {
            for side in [Side::Buy, Side::Sell] {
                let (fill, ink) = big_button(side, ChartPalette::of(id));
                let got = zentra_chart::contrast(ink, fill);
                assert!(got >= 4.5, "{id} {side:?}: {got}");
                assert_eq!(fill.a, 1.0);
            }
        }
        let p = ChartPalette::of("quiet-dark");
        assert_eq!(big_button(Side::Buy, p), (p.buy_bg, p.buy_fg), "other styles keep theirs");
    }
}
