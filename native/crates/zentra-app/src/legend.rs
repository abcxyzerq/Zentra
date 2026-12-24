//! The indicator rows on the chart: name and values, and under the pointer the buttons that
//! hide, set up and remove each one.

use iced::widget::{Row, Space, container, mouse_area, pin, row, stack, text, tooltip};
use iced::{Alignment, Color, Element, Length, Padding};
use zentra_chart::{ChartPalette, with_alpha};

use crate::icons::button::button;
use crate::i18n::msg;
use crate::icons::controls::{icon_button, popover, select_list, semibold, tip};
use crate::icons::glyphs::{self, Shape, glyph};
use crate::state::cell::Place;
use crate::state::legend_app::{LegendMsg, VOLUME};
use crate::state::{App, Cell, ChartKey, Message};

pub(crate) const HEIGHT: f32 = 22.0;
/// Top of the first row, under the chart bar.
const TOP: f32 = 60.0;
const SIZE: f32 = 12.0;
/// The rows have the system's typeface, not the app's.
const FACE: iced::Font = iced::Font::with_name("Segoe UI");

pub(crate) struct Entry {
    pub instance: String,
    pub name: String,
    pub visible: bool,
    values: Vec<(String, Color)>,
}

fn volume_text(v: f64) -> String {
    match v {
        v if v >= 1_000_000.0 => format!("{:.2}M", v / 1_000_000.0),
        v if v >= 1_000.0 => format!("{:.2}K", v / 1_000.0),
        v => format!("{v:.0}"),
    }
}

pub(crate) fn geometry(cell: &Cell) -> zentra_chart::ChartGeometry {
    let (w, h) = cell.view_state.last_plot_size;
    let size = iced::Size::new(w + zentra_chart::PRICE_AXIS_WIDTH, h + zentra_chart::TIME_AXIS_HEIGHT);
    zentra_chart::ChartGeometry::compute(size, &cell.engine.panes, cell.engine.options.price_scale_position)
}

/// The rows of a chart with the top of each, from the chart's own top edge.
pub(crate) fn entries(cell: &Cell) -> Vec<(f32, Entry)> {
    let view = &cell.view_state;
    let p = view.palette;
    let bars = cell.engine.display_bars_ref();
    let at = view.crosshair.bar_index.filter(|&i| view.crosshair.visible && i < bars.len()).or_else(|| bars.len().checked_sub(1));
    let (titles, values) = view.legend;
    let mut main = Vec::new();
    if view.volume {
        let bar = at.and_then(|i| bars.get(i));
        let ink = |up: bool| Color { a: 1.0, ..if up { p.volume_up } else { p.volume_down } };
        main.push(Entry {
            instance: VOLUME.into(),
            name: msg("data.volume", "Volume").into(),
            visible: p.volume_height > 0.0,
            values: bar.map(|b| (volume_text(b.volume), ink(b.is_bullish()))).into_iter().collect(),
        });
    }
    let geom = geometry(cell);
    let mut below: Vec<(String, Vec<Entry>)> = Vec::new();
    for (instance, name, visible) in if titles { cell.shown_indicators() } else { Vec::new() } {
        let active = cell.engine.indicators.get(&instance);
        let pane = active.map_or("main", |a| a.pane_id.as_str());
        let figures = active.into_iter().flat_map(|a| &a.output.plots).filter(|plot| plot.legend).filter_map(|plot| {
            let v = (*plot.values.get(at?)?)?;
            let shown = zentra_chart::format_scale_price(v, false, &Default::default(), &cell.engine.symbol);
            let ink = plot.colors.as_ref().and_then(|c| *c.get(at?)?).map(|[r, g, b, a]| Color::from_rgba8(r, g, b, f32::from(a) / 255.0));
            Some((shown, ink.unwrap_or_else(|| zentra_chart::parse_hex_color(&plot.color, p.text_muted))))
        });
        let entry = Entry { values: if values { figures.collect() } else { Vec::new() }, name, visible, instance: instance.clone() };
        match below.iter_mut().find(|b| b.0 == pane) {
            _ if pane == "main" => main.push(entry),
            Some(b) => b.1.push(entry),
            None => below.push((pane.to_string(), vec![entry])),
        }
    }
    // The one in front of the others comes first.
    let by_layer = |rows: &mut Vec<Entry>| rows.sort_by(|a, b| view.z_of(&b.instance).total_cmp(&view.z_of(&a.instance)));
    by_layer(&mut main);
    below.iter_mut().for_each(|b| by_layer(&mut b.1));
    let mut out = Vec::new();
    let mut place = |top: f32, bottom: f32, rows: Vec<Entry>| {
        let fits = rows.into_iter().enumerate().map(|(i, e)| (top + i as f32 * HEIGHT, e));
        out.extend(fits.take_while(|r| r.0 + HEIGHT <= bottom));
    };
    let bottom = |id: &str| geom.pane_by_id(id).map(|b| (b.top, b.top + b.height));
    for (pane, rows) in std::iter::once(("main".to_string(), main)).chain(below) {
        if let Some((top, bottom)) = bottom(&pane) {
            // Whichever pane is on top has the chart's bar over it.
            place(if top == 0.0 { first(cell) } else { top + 7.0 }, bottom, rows);
        }
    }
    out
}

/// Where the button that folds the rows stands: under the last one of the top pane.
pub fn fold_top(cell: &Cell) -> f32 {
    let end = geometry(cell).panes.iter().find(|b| b.top == 0.0).map_or(0.0, |b| b.height);
    let rows = entries(cell).iter().filter(|r| (0.0..end).contains(&r.0)).count();
    first(cell) + 6.0 + HEIGHT * rows as f32
}

/// The first row's top: a title takes less room than the chart's bar.
fn first(cell: &Cell) -> f32 {
    if cell.view_state.titled { TOP - 26.0 } else { TOP }
}

/// Keeps a control of the chart on screen while the pointer is on it: the crosshair, which
/// brings it out, is gone then.
pub fn hold<'a>(content: impl Into<Element<'a, Message>>, key: &ChartKey, name: &str) -> Element<'a, Message> {
    let hover = |on| Message::Legend(key.clone(), LegendMsg::Hover(name.into(), on));
    mouse_area(content).on_enter(hover(true)).on_exit(hover(false)).into()
}

fn action<'a>(shape: &'static Shape, label: &'static str, message: Message, p: ChartPalette, ui: ChartPalette) -> Element<'a, Message> {
    tip(icon_button(shape, 18.0, 16.0, p.text_muted, false, Some(message), p), label, tooltip::Position::Bottom, ui)
}

pub fn rows<'a>(app: &App, cell: &Cell, key: &ChartKey) -> Element<'a, Message> {
    let (p, ui) = (cell.view_state.on_chart(), cell.view_state.ui);
    let mut layers = stack![].width(Length::Fill).height(Length::Fill);
    for (top, e) in entries(cell) {
        let moving = app.legend_move.as_ref().is_some_and(|h| h.0 == *key && h.1 == e.instance);
        let hovered = moving || app.legend_hover.as_ref().is_some_and(|h| h.0 == *key && h.1 == e.instance);
        let send = |m: LegendMsg| Message::Legend(key.clone(), m);
        let ink = if e.visible { p.text_muted } else { with_alpha(p.text_muted, 0.5) };
        let mut line: Row<'a, Message> = row![text(e.name).size(SIZE).font(zentra_chart::weight(FACE, iced::font::Weight::Semibold)).color(ink)].spacing(6).align_y(Alignment::Center);
        // Digits, so an average width is close enough.
        let wide: f32 = e.values.iter().map(|v| 6.0 + v.0.len() as f32 * SIZE * 0.55).sum();
        if hovered {
            let (eye, label) = if e.visible { (&glyphs::EYE, msg("legend.hide", "Hide")) } else { (&glyphs::EYE_OFF, msg("legend.show", "Show")) };
            line = line
                .push(action(eye, label, send(LegendMsg::Toggle(e.instance.clone())), p, ui))
                .push(action(&glyphs::SETTINGS, msg("legend.settings", "Settings"), send(LegendMsg::Settings(e.instance.clone())), p, ui));
            let targets = cell.move_targets(&e.instance);
            if !targets.is_empty() {
                let menu = moving.then(|| {
                    let options = targets.into_iter().map(|(to, name)| {
                        let label = match (&to, name) {
                            (_, Some(name)) => format!("{} {name}", msg("legend.moveTo", "Move to")),
                            (Place::Main, _) => msg("legend.moveToMain", "Move to main chart").to_string(),
                            _ => msg("legend.newPanel", "New panel below").to_string(),
                        };
                        (label, false, send(LegendMsg::Move(e.instance.clone(), to)))
                    });
                    select_list(options.collect(), 228.0, ui)
                });
                let toggle = send(LegendMsg::MoveMenu(e.instance.clone()));
                line = line.push(popover(action(&glyphs::MOVE, msg("legend.move", "Move to panel"), toggle.clone(), p, ui), menu, toggle));
            }
            line = line
                .push(action(&glyphs::CROSS, msg("legend.remove", "Remove indicator"), send(LegendMsg::Remove(e.instance.clone())), p, ui));
        } else if !e.visible {
            line = line.push(glyph(&glyphs::EYE_OFF, 16.0, ink));
        } else {
            let mut values = Row::new().spacing(5);
            for (value, color) in e.values {
                values = values.push(text(value).size(SIZE).font(FACE).color(color));
            }
            line = line.push(values);
        }
        let face = container(line).height(HEIGHT).align_y(Alignment::Center).padding([0, 6]);
        let face = face.style(move |_| match hovered {
            true => container::Style {
                background: Some(p.bg.into()),
                border: iced::Border { color: p.border, width: 1.0, radius: 4.0.into() },
                ..Default::default()
            },
            // Enough of the ground to read the row over candles.
            false => container::Style { background: Some(with_alpha(p.bg, 0.6).into()), border: iced::border::rounded(4.0), ..Default::default() },
        });
        // The buttons take less room than long values: the pointer stays on the row all the same.
        let rest = if hovered { (wide - 96.0).max(0.0) } else { 0.0 };
        let hover = |on| send(LegendMsg::Hover(e.instance.clone(), on));
        let area = mouse_area(row![face, Space::new().width(rest).height(HEIGHT)])
            .interaction(iced::mouse::Interaction::Crosshair)
            .on_enter(hover(true))
            .on_exit(hover(false))
            .on_press(hover(true))
            .on_right_press(send(LegendMsg::Menu(e.instance.clone())))
            .on_double_click(send(LegendMsg::Settings(e.instance.clone())));
        layers = layers.push(pin(area).x(4.0).y(top));
    }
    layers.into()
}

/// Hides the rows, and brings them back.
pub fn fold_button<'a>(cell: &Cell, key: &ChartKey, indicators: usize) -> Element<'a, Message> {
    let p = cell.view_state.on_chart();
    let folded = cell.view_state.folded;
    let mut line = row![glyph(if folded { &glyphs::CHEVRON } else { &glyphs::UP }, 16.0, with_alpha(p.text_muted, p.text_muted.a * 0.7))].spacing(4).align_y(Alignment::Center);
    if folded {
        line = line.push(text(indicators.to_string()).size(12).font(semibold()).color(p.text_muted));
    }
    let button = button(line)
        .height(22)
        .padding([2, 7])
        .style(move |t, s| {
            let mut style = crate::icons::controls::face(p, None, p.text_muted, p.border, 4.0)(t, s);
            style.background = style.background.or(Some(p.bg.into()));
            style
        })
        .on_press(Message::Legend(key.clone(), LegendMsg::Fold));
    let top = if folded { first(cell) + 6.0 } else { fold_top(cell) };
    container(hold(button, key, "fold")).padding(Padding { left: 10.0, top, ..Padding::ZERO }).into()
}
