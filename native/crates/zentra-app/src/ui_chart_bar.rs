//! The bar on the top left chart: symbol, timeframe, indicators, replay and everything else.

use crate::icons::button::button;
use crate::state::typing::{Picker, TypingMsg};
use iced::widget::{Space, column, container, mouse_area, row, text};
use iced::{Alignment, Color, Element, Length, Padding};
use zentra_chart::{ChartPalette, weight, with_alpha};
use zentra_core::format_timeframe_label;

use crate::icons::glyphs::{self, glyph};
use crate::i18n::msg;
use crate::state::replay_app::{ReplayCommand, ReplayMsg};
use crate::state::{App, Cell, ChartKey, Menu, Message};
use crate::theme::{MEDIUM, SEMIBOLD, ghost_button};

fn item<'a>(content: impl Into<Element<'a, Message>>, width: f32, message: Message, active: bool, p: ChartPalette) -> Element<'a, Message> {
    button(container(content).center(Length::Fill)).width(width).height(26).padding(0).style(ghost_button(p, active)).on_press(message).into()
}

/// The room of a separator, its line included.
const GAP: f32 = 8.5;

fn separator<'a>(p: ChartPalette) -> Element<'a, Message> {
    let line = container(Space::new().width(0.5).height(16)).style(move |_| container::Style {
        background: Some(p.strong.into()),
        ..Default::default()
    });
    container(line).width(GAP).center_x(GAP).into()
}

const LABEL: iced::Font = weight(zentra_chart::TABULAR, MEDIUM);

fn label_width(label: &str) -> f32 {
    zentra_chart::width_in(label, 13.0, LABEL)
}

/// The symbol button's width: its letters stand 0.3 px further apart than usual.
pub fn symbol_width(ticker: &str) -> f32 {
    zentra_chart::text_width_semibold(ticker, 14.0) + ticker.chars().count() as f32 * 0.3 + 14.0
}

/// A narrow chart keeps the interval it shows, and icons without words.
pub fn narrow(cell: &Cell) -> bool {
    cell.view_state.last_plot_size.0 - 11.0 <= 560.0
}

/// The width of the button of `label` beside an icon.
pub fn labelled_width(cell: &Cell, label: &str) -> f32 {
    if narrow(cell) { 30.0 } else { label_width(label) + 36.0 }
}

/// The timeframes on the bar, each with its button's width, and the width of all of it: the
/// starred ones, with the chart's own after them when it is not one, on a narrow chart that one alone. With nothing
/// starred there are none, and one button names the chart's timeframe and opens the list.
///
/// `cell` is the chart the bar lies on, `shown` the one in use, whose timeframe it is.
pub fn timeframes_of(mut list: Vec<String>, cell: &Cell, shown: &Cell) -> (Vec<(String, f32)>, f32) {
    let now = &shown.engine.timeframe;
    if list.is_empty() {
        return (Vec::new(), zentra_chart::text_width_semibold(&format_timeframe_label(now), 13.0) + 33.0);
    }
    if narrow(cell) {
        list = vec![now.clone()];
    } else if !list.contains(now) {
        // Beside the arrow, so that the starred ones keep their places.
        list.push(now.clone());
    }
    let list: Vec<(String, f32)> = list.into_iter().map(|t| (label_width(&format_timeframe_label(&t)) + 14.0, t)).map(|(w, t)| (t, w)).collect();
    let total = list.iter().map(|t| t.1 + 2.0).sum::<f32>() + 18.0;
    (list, total)
}

/// The bar names the chart `key` it lies on, `cell`; the rest of it is about the one in use.
pub fn chart_bar<'a>(app: &'a App, cell: &'a Cell, key: ChartKey, replaying: bool) -> Element<'a, Message> {
    let p = cell.view_state.on_chart();
    let used = app.doc.tab(&key.0).map(|t| (t.id.clone(), t.workspace.active().id.clone()));
    let shown = used.filter(|k| *k != app.active).map_or(&**app, |k| app.cells.get(&k).unwrap_or(cell));
    let strong = weight(zentra_chart::TABULAR, SEMIBOLD);
    let ticker = &cell.engine.symbol.ticker;
    let letters = ticker.chars().map(|c| text(c.to_string()).size(14).font(strong).color(p.bright).into());
    let letters = iced::widget::Row::with_children(letters).spacing(0.3);
    let symbol = item(letters, symbol_width(ticker), Message::SearchSymbol(key), app.typing.picker == Some(Picker::Symbols), p);
    let timeframe = row![
        text(format_timeframe_label(&shown.engine.timeframe)).size(13).font(strong).color(p.bright),
        glyph(&glyphs::CHEVRON, 14.0, p.bright),
    ]
    .spacing(4)
    .align_y(Alignment::Center);
    let labelled = |shape, label: &'static str| {
        let words = (!narrow(cell)).then(|| text(label).size(13).font(LABEL).color(p.bright).wrapping(text::Wrapping::None));
        row![glyph(shape, 16.0, p.bright)].push(words).spacing(6).align_y(Alignment::Center)
    };
    let open = |content, width| item(content, width, Message::OpenMenu(Menu::Timeframe), app.menu == Some(Menu::Timeframe), p);
    let (starred, all) = timeframes_of(app.favorite_timeframes(), cell, shown);
    let timeframe: Element<'a, Message> = if starred.is_empty() {
        open(Element::from(timeframe), all)
    } else {
        let chips = starred.into_iter().fold(iced::widget::Row::new().spacing(2), |line, (tf, width)| {
            let label = text(format_timeframe_label(&tf)).size(13).font(LABEL).color(p.bright).wrapping(text::Wrapping::None);
            let on = tf == shown.engine.timeframe;
            line.push(item(label, width, Message::SelectTimeframe(tf), on, p))
        });
        chips.push(open(glyph(&glyphs::CHEVRON, 14.0, p.text_muted), 18.0)).into()
    };
    let (indicators, replay) = (msg("toolbar.indicators", "Indicators"), msg("toolbar.replay", "Replay"));
    let play: Element<'a, Message> = if app.platform.trades() {
        row![separator(p), item(labelled(&glyphs::REPLAY, replay), labelled_width(cell, replay), Message::Replay(ReplayMsg::Command(ReplayCommand::Toggle)), replaying, p)].align_y(Alignment::Center).into()
    } else {
        Space::new().into()
    };
    let bar = row![
        symbol,
        separator(p),
        timeframe,
        separator(p),
        item(labelled(&glyphs::INDICATORS, indicators), labelled_width(cell, indicators), Message::Typing(TypingMsg::Toggle(Picker::Indicators)), app.typing.picker == Some(Picker::Indicators), p),
        play,
        Space::new().width(2),
        item(glyph(&glyphs::DOTS, 16.0, p.text_muted), 32.0, Message::OpenMenu(Menu::More), app.menu == Some(Menu::More), p),
    ]
    .align_y(Alignment::Center);
    let bar = container(bar).padding([1, 0]).style(move |_| container::Style {
        background: Some(with_alpha(p.bg, 0.87).into()),
        border: iced::Border { radius: 6.0.into(), ..Default::default() },
        ..Default::default()
    });
    let market = market(cell, replaying, p).map(|m| container(m).padding(Padding { left: 7.0, top: 2.0, ..Padding::ZERO }));
    container(column![bar].push(market))
        .padding(Padding { left: 3.0, top: 4.0, ..Padding::ZERO })
        .into()
}

/// The market's state. A replaying chart shows that in its place, whatever the status line shows.
fn market<'a>(cell: &Cell, replaying: bool, p: ChartPalette) -> Option<Element<'a, Message>> {
    let (mark, tone, ground) = if replaying { (&glyphs::REPLAYING, p.bg, p.bright) } else { (&glyphs::SUN, p.bull, Color { a: 0.2, ..p.bull }) };
    let hint = if replaying { msg("chart.replaying", "Replay Mode") } else { msg("chart.market_open", "Market Open") };
    (replaying || cell.view_state.status.market).then(|| {
        let size = if replaying { 16.0 } else { 13.0 };
        let badge = container(glyph(mark, size, tone)).center(16).style(move |_| container::Style {
            background: Some(ground.into()),
            border: iced::Border { radius: 8.0.into(), ..Default::default() },
            ..Default::default()
        });
        crate::icons::controls::tip(badge, hint, iced::widget::tooltip::Position::Bottom, cell.view_state.ui)
    })
}

/// What the other charts show in place of the bar: their symbol, which opens the search, and timeframe.
pub fn title<'a>(app: &'a App, cell: &'a Cell, key: ChartKey, replaying: bool) -> Element<'a, Message> {
    let p = cell.view_state.on_chart();
    let name = &cell.engine.symbol.ticker;
    row![
        crate::icons::badges::symbol_icon(name, app.about(name), p.bg, 18.0),
        Space::new().width(8),
        mouse_area(text(name.clone()).size(14).font(weight(zentra_chart::TABULAR, SEMIBOLD)).color(p.text))
            .interaction(iced::mouse::Interaction::Pointer)
            .on_press(Message::SearchSymbol(key)),
        Space::new().width(4),
        // On the name's baseline.
        container(text(format!("· {}", format_timeframe_label(&cell.engine.timeframe))).size(12).font(weight(zentra_chart::TABULAR, SEMIBOLD)).color(with_alpha(p.text, 0.62))).padding(Padding { top: 3.0, ..Padding::ZERO }),
        Space::new().width(8),
    ]
    .push(market(cell, replaying, p))
    .align_y(Alignment::Center)
    .padding(Padding { left: 10.0, top: 9.0, ..Padding::ZERO })
    .into()
}
