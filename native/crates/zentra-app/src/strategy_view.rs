//! The Strategies panel: its toolbar, the canvas with its charts, the open orders, and what floats
//! over them (lists, menus and the dialogs).

use iced::advanced::widget::{Operation, Tree, Widget, tree};
use iced::advanced::{Clipboard, Shell, layout, renderer};
use iced::advanced::layout::Layout;
use iced::mouse;
use iced::widget::{Column, Space, column, container, mouse_area, opaque, pin, row, scrollable, stack, text};
use iced::{Alignment, Color, Element, Length, Padding, Point, Rectangle, Size};
use zentra_algo::live_runner::LiveSizing;
use zentra_algo::properties::Sizing;
use zentra_algo::script::{InputSpec, InputType};
use zentra_algo::strategy_links::Link;
use zentra_chart::{ChartPalette, chart_canvas};

use crate::icons::button::button;
use crate::demo_data::DEMO_SYMBOLS;
use crate::i18n::msg;
use crate::icons::controls::{self, Entry, Item, Look, semibold};
use crate::icons::glyphs::{self, glyph};
use crate::state::script_store::is_strategy;
use crate::state::strategy_app::canvas::{self, ORDERS_W, Stage, TOOLBAR};
use crate::state::strategy_app::{LinkForm, LinkState, Overlay, StrategyMsg, TIMEFRAMES, bare, money, date_label, sizing_label};
use crate::state::{App, Message, RightPanel};

fn send(m: StrategyMsg) -> Message {
    Message::Strategy(m)
}

fn open(o: Overlay) -> Message {
    send(StrategyMsg::Open(Box::new(o)))
}

fn rule<'a>(p: ChartPalette) -> Element<'a, Message> {
    container(Space::new().width(Length::Fill).height(1))
        .style(move |_| container::Style { background: Some(p.border.into()), ..Default::default() })
        .into()
}

fn fill(c: Color) -> impl Fn(&iced::Theme) -> container::Style {
    move |_| container::Style { background: Some(c.into()), ..Default::default() }
}

fn plain<'a>(label: &'a str, message: Option<Message>, on: bool, p: ChartPalette) -> Element<'a, Message> {
    let ink = if on { p.bright } else { p.text_muted };
    button(container(text(label).size(13)).center_y(Length::Fill))
        .height(30)
        .padding([0, 12])
        .style(controls::face(p, on.then_some(p.selected), ink, Color::TRANSPARENT, 6.0))
        .on_press_maybe(message)
        .into()
}

/// Maximize and close, in the docked panel's header row or the window's.
pub fn head_buttons<'a>(app: &App, p: ChartPalette) -> Element<'a, Message> {
    let size = if app.strategies.maximized { &glyphs::DOCK } else { &glyphs::COVER };
    let title = text(msg("toolbar.strategies", "Strategies")).size(16).font(semibold()).color(p.bright);
    if app.front_tool().is_some() {
        return title.into();
    }
    row![
        title,
        Space::new().width(1),
        controls::icon_button(size, 26.0, 15.0, p.text_muted, false, Some(send(StrategyMsg::Cover)), p),
        controls::icon_button(&glyphs::CROSS, 26.0, 16.0, p.text_muted, false, Some(Message::ToggleRightPanel(RightPanel::Strategies)), p),
    ]
    .spacing(6)
    .align_y(Alignment::Center)
    .into()
}

/// The toolbar's "+ …" buttons, with a drawn plus.
fn add_button<'a>(label: &'a str, message: Message, p: ChartPalette) -> Element<'a, Message> {
    let plus = glyph(&glyphs::PLUS, 14.0, p.text);
    button(row![plus, text(label).size(13)].spacing(6).align_y(Alignment::Center))
        .height(30)
        .padding([6, 14])
        .style(move |t: &iced::Theme, status| {
            let mut s = controls::face(p, None, p.text, p.border, 6.0)(t, status);
            s.background = s.background.or(Some(p.bg.into()));
            s
        })
        .on_press(message)
        .into()
}

fn toolbar<'a>(app: &'a App, width: f32, p: ChartPalette) -> Element<'a, Message> {
    let s = &app.strategies;
    let symbols = Overlay::Symbols { query: String::new(), tf: "60".into(), tf_open: false };
    let states: Vec<LinkState> = s.canvas.links.iter().map(|l| app.link_state(l)).collect();
    let count = |want: LinkState| states.iter().filter(|x| **x == want).count();
    let mut counts = msg("strategy.counts", "{live} live · {paused} paused").replace("{live}", &count(LinkState::Live).to_string()).replace("{paused}", &count(LinkState::Paused).to_string());
    if count(LinkState::Stopped) > 0 {
        counts.push_str(&msg("strategy.counts_stopped", " · {stopped} stopped").replace("{stopped}", &count(LinkState::Stopped).to_string()));
    }
    let on = s.runner.connected();
    let dot = container(Space::new().width(8).height(8)).style(move |_| container::Style {
        background: Some(if on { p.bull } else { p.text_muted }.into()),
        border: iced::border::rounded(4.0),
        ..Default::default()
    });
    let mut bar = row![
        add_button(msg("strategy.add_symbol", "Symbol"), open(symbols), p),
        add_button(msg("strategy.add_strategy", "Strategy"), open(Overlay::Strategies), p),
        plain(msg("strategy.shared", "Shared settings"), Some(open(Overlay::Shared)), matches!(s.overlay, Some(Overlay::Shared)), p),
        plain(msg("strategy.orders", "Orders"), Some(send(StrategyMsg::Orders)), s.orders_shown, p),
        Space::new().width(Length::Fill),
        dot,
    ]
    .spacing(8)
    .align_y(Alignment::Center);
    if width > 640.0 {
        let text_of = if on { msg("strategy.connected", "ZentraAlgo connected") } else { msg("strategy.disconnected", "ZentraAlgo not connected") };
        bar = bar.push(text(text_of).size(12).color(p.text_muted));
    }
    bar = bar
        .push(text(counts).size(12).color(p.text_muted))
        .push(controls::outline_button(msg("strategy.pause_all", "Pause all"), (count(LinkState::Live) > 0).then(|| send(StrategyMsg::PauseAll)), p));
    column![container(bar).padding(Padding { left: 14.0, right: 8.0, top: 0.0, bottom: 0.0 }).center_y(TOOLBAR - 1.0).width(Length::Fill).style(fill(p.over(p.surface))), rule(p)].into()
}

/// The canvas with the charts on it, the zoom box and the open orders.
fn stage<'a>(app: &'a App, p: ChartPalette) -> Element<'a, Message> {
    let size = canvas::stage_size(app);
    let world = iced::widget::canvas::Canvas::new(Stage { app, p }).width(Length::Fill).height(Length::Fill);
    let mut layers = stack![world].width(Length::Fill).height(Length::Fill);
    for n in &app.strategies.canvas.charts {
        let Some(node) = app.strategies.charts.nodes.get(&n.id) else { continue };
        let r = canvas::plot_rect(app, n);
        // The stage's layer clips what hangs over its edges.
        if r.x >= size.width || r.y >= size.height || r.x + r.width <= 0.0 || r.y + r.height <= 0.0 || node.cell.engine.visible_bars().is_empty() {
            continue;
        }
        let id = n.id.clone();
        let chart = chart_canvas(&node.cell.engine, &node.cell.view_state, move |i| send(StrategyMsg::Chart(id.clone(), i)));
        let id = n.id.clone();
        let chart = mouse_area(chart).on_right_press(open(Overlay::ChartMenu(id, Point::new(r.x + 8.0, r.y + 8.0))));
        layers = layers.push(pin(container(chart).width(r.width).height(r.height)).x(r.x).y(r.y));
    }
    let zoom = app.strategies.canvas.view.zoom;
    let step = |label: &'static str, by: f32| {
        button(container(text(label).size(17)).center(26))
            .padding(0)
            .style(controls::face(p, None, p.text, Color::TRANSPARENT, 6.0))
            .on_press(send(StrategyMsg::Zoom(by)))
    };
    let zoom_box = container(
        row![
            step("−", 1.0 / 1.2),
            container(text(format!("{}%", (zoom * 100.0).round())).size(12)).center_x(46),
            step("+", 1.2),
            controls::outline_button(msg("strategy.fit", "Fit"), Some(send(StrategyMsg::Fit)), p),
        ]
        .spacing(2)
        .align_y(Alignment::Center),
    )
    .padding(2)
    .style(controls::popup(p, p.border, 6.0));
    layers = layers.push(container(opaque(zoom_box)).align_bottom(Length::Fill).padding(12));
    // A chart that hangs over an edge takes no pointer from outside the stage.
    let layers = Element::new(Within(container(layers).width(Length::Fill).height(Length::Fill).clip(true).into()));
    if app.strategies.orders_shown {
        row![layers, orders(app, p)].height(Length::Fill).into()
    } else {
        layers
    }
}

/// Each link's positions, by its magic number.
fn orders<'a>(app: &'a App, p: ChartPalette) -> Element<'a, Message> {
    let mut groups = Column::new();
    let (mut count, mut total) = (0, 0.0);
    for link in &app.strategies.canvas.links {
        let positions: Vec<_> = app.trading.feed.snapshot.iter().flat_map(|s| &s.positions).filter(|q| q.magic == link.magic).collect();
        if positions.is_empty() {
            continue;
        }
        let market = app.strategies.canvas.charts.iter().find(|n| n.id == link.chart_id).map(|n| format!("{} {}", bare(&n.symbol), canvas::tf_label(&n.timeframe))).unwrap_or_default();
        let head = row![
            text(app.script_name(&link.strategy_id)).size(13).font(semibold()).color(p.bright),
            text(market).size(11).color(p.text_muted),
            Space::new().width(Length::Fill),
            controls::badge(canvas::state_label(app.link_state(link)), p.bright, p),
        ]
        .spacing(6)
        .align_y(Alignment::Center);
        let mut group = column![head].spacing(4);
        for q in positions {
            count += 1;
            let profit = q.profit + q.swap;
            total += profit;
            let buy = q.side == "buy";
            let d = q.digits as usize;
            let mut note = vec![format!("#{} · {}", q.ticket, msg("strategy.since_date", "since {date}").replace("{date}", &date_label(q.time)))];
            if q.sl > 0.0 {
                note.push(format!("SL {:.d$}", q.sl));
            }
            if q.tp > 0.0 {
                note.push(format!("TP {:.d$}", q.tp));
            }
            group = group.push(
                column![
                    row![
                        text(if buy { msg("strategy.long", "Long") } else { msg("strategy.short", "Short") }).size(12).font(semibold()).color(if buy { p.up_text } else { p.down_text }),
                        text(format!("{} {} @ {:.d$}", (q.volume * 100.0).round() / 100.0, bare(&q.symbol), q.price)).size(12),
                        Space::new().width(Length::Fill),
                        text(money(profit)).size(12).font(semibold()).color(if profit >= 0.0 { p.up_text } else { p.down_text }),
                    ]
                    .spacing(8),
                    text(note.join(" · ")).size(11).color(p.text_muted),
                ]
                .spacing(2),
            );
        }
        groups = groups.push(container(group).padding([8, 12])).push(rule(p));
    }
    let mut summary = row![text(msg("strategy.open_count", "{count} open").replace("{count}", &count.to_string())).size(12).color(p.text_muted)].spacing(6);
    if count > 0 {
        summary = summary.push(text(money(total)).size(12).font(semibold()).color(if total >= 0.0 { p.up_text } else { p.down_text }));
    }
    let head = row![text(msg("strategy.open_orders", "Open orders")).size(13).font(semibold()).color(p.bright), Space::new().width(Length::Fill), summary]
        .align_y(Alignment::Center);
    let body: Element<'a, Message> = if count == 0 {
        container(text(msg("strategy.no_orders", "No strategy has a position or a pending order open.")).size(12).color(p.text_muted)).padding([16, 12]).into()
    } else {
        scrollable(groups).height(Length::Fill).direction(controls::scrollbar()).style(controls::scroll_style(p)).into()
    };
    let edge = container(Space::new().width(1).height(Length::Fill)).style(fill(p.border));
    row![edge, container(column![container(head).padding([10, 12]), rule(p), body]).width(ORDERS_W - 1.0).height(Length::Fill).style(fill(p.over(p.surface)))].into()
}

/// The panel, `width` wide.
pub fn panel<'a>(app: &'a App, width: f32, p: ChartPalette) -> Element<'a, Message> {
    let mut body = column![];
    if !app.strategies.maximized {
        body = body.push(container(head_buttons(app, p)).padding([0, 10]).center_y(36).width(Length::Fill).style(fill(p.over(p.surface)))).push(rule(p));
    }
    let body = body.push(toolbar(app, width, p)).push(stage(app, p));
    let mut layers = stack![container(body).width(width).height(Length::Fill).style(fill(p.over(p.bg)))];
    if let Some(overlay) = &app.strategies.overlay {
        layers = layers.push(floating(app, overlay, width, p));
    }
    let edge = container(Space::new().width(1).height(Length::Fill)).style(fill(p.border));
    row![edge, container(layers).width(width)].into()
}

/// A list or menu at `at`, closed by a press outside it.
fn at<'a>(content: Element<'a, Message>, at: Point) -> Element<'a, Message> {
    let outside = mouse_area(Space::new().width(Length::Fill).height(Length::Fill)).on_press(send(StrategyMsg::Close));
    stack![outside, pin(opaque(content)).x(at.x).y(at.y)].width(Length::Fill).height(Length::Fill).into()
}

fn menu<'a>(items: Vec<Entry<'a, Message>>, width: f32, p: ChartPalette) -> Element<'a, Message> {
    controls::menu(items, Look::Values, width, 320.0, p)
}

fn item<'a>(label: impl Into<String>, message: Option<Message>) -> Entry<'a, Message> {
    Entry::Item(Item::new(label, message))
}

fn floating<'a>(app: &'a App, overlay: &'a Overlay, width: f32, p: ChartPalette) -> Element<'a, Message> {
    let s = &app.strategies;
    let header = if s.maximized { 0.0 } else { 37.0 };
    // Stage points to panel points.
    let place = |point: Point| Point::new(point.x.min(width - 190.0).max(4.0), point.y + header + TOOLBAR - 1.0);
    let under = header + TOOLBAR - 3.0;
    match overlay {
        Overlay::Symbols { query, tf, tf_open } => at(symbols(app, query, tf, *tf_open, p), Point::new(17.0, under)),
        Overlay::Strategies => {
            let scripts: Vec<_> = app.scripts.list().into_iter().filter(|x| is_strategy(&x.source)).collect();
            let items = if scripts.is_empty() {
                vec![item(msg("strategy.none_yet", "No strategies yet: write one in the Script tab"), None)]
            } else {
                scripts
                    .iter()
                    .map(|x| {
                        let on = s.canvas.strategies.iter().any(|n| n.id == x.id);
                        item(app.script_name(&x.id), (!on).then(|| send(StrategyMsg::AddStrategy(x.id.clone()))))
                    })
                    .collect()
            };
            at(menu(items, if scripts.is_empty() { 300.0 } else { 180.0 }, p), Point::new(111.0, under + 5.0))
        }
        Overlay::Shared => {
            let typed = s.charts.shared_typed.as_ref();
            let shared = &s.canvas.shared;
            let shown = |field: &str, value: String| typed.filter(|t| t.0 == field).map_or(value, |t| t.1.clone());
            let fields = sizing_fields(
                shared,
                (&shown("size", shared.size.to_string()), &shown("pyramiding", shared.pyramiding.to_string())),
                None,
                |next| send(StrategyMsg::Shared(next)),
                |field, text| send(StrategyMsg::SharedTyped(field.into(), text)),
                p,
            );
            let body = column![text(msg("strategy.shared", "Shared settings")).size(13).font(semibold()).color(p.bright), fields].spacing(8);
            at(container(body).width(298).padding(9).style(controls::popup(p, p.border, 6.0)).into(), Point::new(222.0, under - 1.0))
        }
        Overlay::Timeframes(chart, point) => {
            let current = s.canvas.charts.iter().find(|n| &n.id == chart).map(|n| n.timeframe.clone()).unwrap_or_default();
            let items = TIMEFRAMES
                .iter()
                .map(|t| {
                    let mut i = Item::new(canvas::tf_label(t), Some(send(StrategyMsg::Timeframe(chart.clone(), (*t).into()))));
                    i.checked = *t == current;
                    Entry::Item(i)
                })
                .collect();
            at(menu(items, 120.0, p), place(*point))
        }
        Overlay::Presets(chart, point) => {
            let library = app.library();
            let current = s.canvas.charts.iter().find(|n| &n.id == chart).and_then(|n| n.preset.clone());
            let mut items = vec![item(msg("strategy.no_preset", "No preset"), Some(send(StrategyMsg::Preset(chart.clone(), None))))];
            let names: Vec<String> = library.presets.iter().map(|p| p.name.clone()).collect();
            if names.is_empty() {
                items.push(Entry::Separator);
                items.push(item(msg("strategy.save_preset", "Save a layout preset from the top bar first"), None));
            }
            for name in names {
                let mut i = Item::new(name.clone(), Some(send(StrategyMsg::Preset(chart.clone(), Some(name.clone())))));
                i.checked = current.as_deref() == Some(name.as_str());
                items.push(Entry::Item(i));
            }
            at(menu(items, 270.0, p), place(*point))
        }
        Overlay::ChartMenu(chart, point) => {
            let items = vec![
                item(msg("strategy.reset_view", "Reset chart view"), Some(send(StrategyMsg::ResetChart(chart.clone())))),
                Entry::Separator,
                item(msg("strategy.chart_settings", "Settings…"), Some(send(StrategyMsg::Settings(chart.clone())))),
            ];
            at(menu(items, 180.0, p), place(*point))
        }
        Overlay::LinkMenu(id, point) => {
            let Some(link) = s.link(id) else { return Space::new().into() };
            let first = if app.link_state(link) == LinkState::Live {
                item(msg("strategy.pause", "Pause"), Some(send(StrategyMsg::Pause(id.clone()))))
            } else {
                item(msg("strategy.start", "Start live…"), app.scripts.get(&link.strategy_id).filter(|_| app.platform.trades()).map(|_| send(StrategyMsg::AskLive(id.clone()))))
            };
            let items = vec![
                first,
                item(msg("strategy.inputs_menu", "Inputs and size…"), Some(send(StrategyMsg::Inputs(id.clone())))),
                item(msg("strategy.backtest", "Backtest this link"), Some(send(StrategyMsg::Backtest(id.clone())))),
                Entry::Separator,
                item(msg("strategy.unlink_menu", "Unlink…"), Some(send(StrategyMsg::Unlink(id.clone())))),
            ];
            at(menu(items, 180.0, p), place(*point))
        }
        Overlay::Gear(strategy, point) => {
            let items = s
                .canvas
                .links
                .iter()
                .filter(|l| &l.strategy_id == strategy)
                .map(|l| item(market(app, l), Some(send(StrategyMsg::Inputs(l.id.clone())))))
                .collect();
            at(menu(items, 180.0, p), place(*point))
        }
        // Dialogs stand over the whole window: `window_dialog`.
        Overlay::Link(_) | Overlay::StartLive(_) | Overlay::Unlink(_) | Overlay::Remove { .. } => Space::new().into(),
    }
}

/// The panel's dialog, centred on `window`.
pub fn window_dialog<'a>(app: &'a App, window: &str, p: ChartPalette) -> Option<Element<'a, Message>> {
    if app.right_panel != RightPanel::Strategies {
        return None;
    }
    let s = &app.strategies;
    Some(match s.overlay.as_ref()? {
        Overlay::Link(form) => link_dialog(app, form, window, p),
        Overlay::StartLive(run) => {
            let account = app.trading.feed.snapshot.as_ref().map(|s| msg("strategy.on_account", " on account {login}").replace("{login}", &s.account.login.to_string())).unwrap_or_default();
            let first = msg("strategy.confirm_text", "“{name}” will trade {symbol} {timeframe} through ZentraAlgo under magic {magic}, with real orders{account}.")
                .replace("{name}", &run.name)
                .replace("{symbol}", &run.symbol)
                .replace("{timeframe}", &canvas::tf_label(&run.timeframe))
                .replace("{magic}", &run.magic.to_string())
                .replace("{account}", &account);
            let mut lines = vec![first, msg("strategy.confirm_pause", "Pause or unlink it at any time; its open position stays open.").into()];
            if !s.runner.connected() {
                lines.push(msg("strategy.confirm_offline", "ZentraAlgo is not connected in MetaTrader 5 yet: trading starts once it connects.").into());
            }
            confirm(app, msg("strategy.confirm_title", "Trade this link live?"), lines, msg("strategy.confirm_start", "Start live"), StrategyMsg::ConfirmLive, window, p)
        }
        Overlay::Unlink(id) => {
            let link = s.link(id)?;
            let line = msg("strategy.unlink_text", "{name} stops trading under magic {magic}. Its open position stays open; close it in MetaTrader 5 if needed.")
                .replace("{name}", &app.script_name(&link.strategy_id))
                .replace("{magic}", &link.magic.to_string());
            confirm(app, msg("strategy.unlink_title", "Unlink and stop?"), vec![line], msg("strategy.unlink", "Unlink"), StrategyMsg::ConfirmUnlink(id.clone()), window, p)
        }
        Overlay::Remove { live, .. } => {
            let line = msg("strategy.remove_text", "{count} live run(s) stop. Open positions stay open.").replace("{count}", &live.to_string());
            confirm(app, msg("strategy.remove_title", "Remove and stop?"), vec![line], msg("strategy.remove", "Remove"), StrategyMsg::ConfirmRemove, window, p)
        }
        _ => return None,
    })
}

const SEARCH: &str = "strategy-search";

/// The list that adds a chart: the terminal's symbols, or the demo's.
fn symbols<'a>(app: &'a App, query: &'a str, tf: &str, tf_open: bool, p: ChartPalette) -> Element<'a, Message> {
    let wanted = query.trim().to_ascii_lowercase();
    let listed: Vec<(String, String)> = if app.feed_connected && !app.feed_symbols.is_empty() {
        app.feed_symbols.iter().map(|s| (s.name.clone(), s.description.clone().unwrap_or_default())).collect()
    } else {
        DEMO_SYMBOLS.iter().map(|s| (s.ticker.to_string(), s.description.to_string())).collect()
    };
    let found: Vec<_> = listed.into_iter().filter(|(t, d)| wanted.is_empty() || t.to_ascii_lowercase().contains(&wanted) || d.to_ascii_lowercase().contains(&wanted)).take(60).collect();
    let choices = TIMEFRAMES.iter().map(|t| (canvas::tf_label(t), *t == tf, send(StrategyMsg::PickTf((*t).into())))).collect();
    let pick = controls::popover(
        container(controls::select_face(&canvas::tf_label(tf), 64.0, tf_open, send(StrategyMsg::TfList), p)).height(28),
        tf_open.then(|| controls::select_list(choices, 64.0, p)),
        send(StrategyMsg::TfList),
    );
    let first = found.first().map_or_else(|| query.to_string(), |f| f.0.clone());
    let search = controls::field(msg("strategy.search", "Search symbols…"), query, |q| send(StrategyMsg::Query(q)), p).id(SEARCH).size(13).padding([5, 8]).on_submit(send(StrategyMsg::AddSymbol(first)));
    let empty = found.is_empty();
    let list = found.into_iter().fold(Column::new(), |list, (ticker, description)| {
        list.push(
            button(row![text(ticker.clone()).size(13).font(semibold()), text(description).size(12).color(p.text_muted)].spacing(8).align_y(Alignment::Center))
                .width(Length::Fill)
                .height(30)
                .padding([6, 8])
                .style(controls::face(p, None, p.bright, Color::TRANSPARENT, 4.0))
                .on_press(send(StrategyMsg::AddSymbol(ticker))),
        )
    });
    let list: Element<'a, Message> = if empty {
        let words = if query.trim().is_empty() { msg("strategy.no_symbols", "No symbols loaded yet.") } else { msg("strategy.press_enter", "Press Enter to add it as typed.") };
        container(text(words).size(12).color(p.text_muted)).padding(8).into()
    } else {
        container(scrollable(list).direction(controls::scrollbar()).style(controls::scroll_style(p))).max_height(260).into()
    };
    let body = column![row![search, pick].spacing(6).align_y(Alignment::Center), list].spacing(6);
    container(body).width(300).padding(8).style(controls::popup(p, p.border, 6.0)).into()
}

fn market(app: &App, link: &Link) -> String {
    app.strategies
        .canvas
        .charts
        .iter()
        .find(|n| n.id == link.chart_id)
        .map_or_else(|| link.chart_id.clone(), |n| format!("{} {}", bare(&n.symbol), canvas::tf_label(&n.timeframe)))
}

fn footer<'a>(yes: &'a str, message: Option<Message>, danger: bool, p: ChartPalette) -> Element<'a, Message> {
    let ink = if danger { p.down_text } else { p.accent_text };
    let ground = if danger { p.bear.scale_alpha(0.16) } else { p.selected };
    row![
        Space::new().width(Length::Fill),
        plain(msg("dialog.cancel", "Cancel"), Some(send(StrategyMsg::Close)), false, p),
        button(container(text(yes).size(13)).center_y(Length::Fill)).height(34).padding([0, 12]).style(controls::face(p, Some(ground), ink, Color::TRANSPARENT, 6.0)).on_press_maybe(message),
    ]
    .spacing(12)
    .align_y(Alignment::Center)
    .into()
}

fn dialog<'a>(app: &App, title: String, body: Element<'a, Message>, wide: f32, window: &str, p: ChartPalette) -> Element<'a, Message> {
    let size = app.window_size(window);
    let wide = wide.min(size.width - 16.0);
    let at = Point::new((size.width - wide) / 2.0, size.height * 0.1) + app.dialog_offset;
    let at = Point::new(at.x.max(0.0).round(), at.y.max(0.0).round());
    controls::dialog(title, "", body, (wide, None), at, send(StrategyMsg::Close), Message::DialogGrab, p)
}

fn confirm<'a>(app: &App, title: &str, lines: Vec<String>, yes: &'a str, message: StrategyMsg, window: &str, p: ChartPalette) -> Element<'a, Message> {
    let body = lines.into_iter().fold(Column::new().spacing(8), |c, l| c.push(text(l).size(13).line_height(iced::Pixels(16.0)).color(p.text)));
    let body = column![body, footer(yes, Some(send(message)), true, p)].spacing(16).padding(16);
    dialog(app, title.to_string(), body.into(), 560.0, window, p)
}

fn labelled<'a>(label: impl text::IntoFragment<'a>, control: Element<'a, Message>, p: ChartPalette) -> Element<'a, Message> {
    row![text(label).size(12).color(p.text).width(Length::Fill), control].spacing(10).align_y(Alignment::Center).into()
}

/// The order size and pyramiding of a link or of all.
fn sizing_fields<'a>(
    value: &LiveSizing,
    typed: (&str, &str),
    list_open: Option<(bool, Message, Message)>,
    set: impl Fn(LiveSizing) -> Message + 'a,
    edit: impl Fn(&'static str, String) -> Message + Copy + 'a,
    p: ChartPalette,
) -> Element<'a, Message> {
    let toggled = LiveSizing { from_script: !value.from_script, ..value.clone() };
    let mut rows = column![labelled(msg("strategy.from_script", "Order size from the script"), controls::switch(value.from_script, Some(set(toggled)), p), p)].spacing(8);
    if !value.from_script {
        rows = rows.push(labelled(msg("strategy.order_size", "Order size"), controls::field("", typed.0, move |t| edit("size", t), p).width(130).into(), p));
        let choices = [Sizing::Lots, Sizing::Equity, Sizing::Risk].map(|k| (sizing_label(k).to_string(), k == value.sizing, set(LiveSizing { sizing: k, ..value.clone() })));
        // The shared popover has no open list of its own: its choices show side by side.
        let control: Element<'a, Message> = match list_open {
            Some((true, _, close)) => controls::popover(controls::select_face(sizing_label(value.sizing), 130.0, true, close.clone(), p), Some(controls::select_list(choices.into(), 130.0, p)), close),
            Some((false, open, _)) => controls::select_face(sizing_label(value.sizing), 130.0, false, open, p),
            None => {
                let next = match value.sizing {
                    Sizing::Lots => Sizing::Equity,
                    Sizing::Equity => Sizing::Risk,
                    Sizing::Risk => Sizing::Lots,
                };
                controls::select_face(sizing_label(value.sizing), 130.0, false, set(LiveSizing { sizing: next, ..value.clone() }), p)
            }
        };
        rows = rows.push(labelled(msg("strategy.size_in", "Size in"), control, p));
    }
    rows.push(labelled(msg("strategy.pyramiding", "Pyramiding"), controls::field("", typed.1, move |t| edit("pyramiding", t), p).width(130).into(), p)).into()
}

fn input_row<'a>(form: &'a LinkForm, spec: &'a InputSpec, p: ChartPalette) -> Option<Element<'a, Message>> {
    let key = spec.key.clone();
    let value = form.values.get(&key).unwrap_or(&spec.defval);
    let typed = form.typed.get(&key).cloned().unwrap_or_default();
    let numeric = matches!(spec.kind, InputType::Int | InputType::Float) && value.is_number();
    let words = matches!(spec.kind, InputType::String | InputType::Color | InputType::Symbol);
    let control: Element<'a, Message> = if spec.kind == InputType::Bool {
        let on = value == &serde_json::Value::Bool(true);
        controls::switch(on, Some(send(StrategyMsg::Toggle(key, !on))), p)
    } else if spec.kind == InputType::String && spec.options.as_ref().is_some_and(|o| !o.is_empty()) {
        let opened = form.open.as_deref() == Some(spec.key.as_str());
        let choices: Vec<_> = spec.options.iter().flatten().map(|o| (o.clone(), *o == typed, send(StrategyMsg::Field(key.clone(), o.clone())))).collect();
        let list = opened.then(|| controls::select_list(choices, 130.0, p));
        let toggle = send(StrategyMsg::OpenList((!opened).then(|| key.clone())));
        controls::popover(controls::select_face(&typed, 130.0, opened, toggle, p), list, send(StrategyMsg::OpenList(None)))
    } else if numeric || words {
        controls::field("", &typed, move |t| send(StrategyMsg::Field(key.clone(), t)), p).width(130).into()
    } else {
        return None;
    };
    let label = if spec.title.is_empty() { &spec.key } else { &spec.title };
    Some(labelled(label.as_str(), control, p))
}

fn link_dialog<'a>(app: &'a App, form: &'a LinkForm, window: &str, p: ChartPalette) -> Element<'a, Message> {
    let s = &app.strategies;
    let chart = s.canvas.charts.iter().find(|n| n.id == form.chart);
    let on = chart.map(|n| format!("{} {}", bare(&n.symbol), canvas::tf_label(&n.timeframe))).unwrap_or_default();
    let title = msg("strategy.link_title", "{name} on {market}").replace("{name}", &app.script_name(&form.strategy)).replace("{market}", &on);

    let others: Vec<(String, String)> = s
        .canvas
        .links
        .iter()
        .filter(|l| l.strategy_id == form.strategy && Some(&l.id) != form.link.as_ref())
        .map(|l| (l.id.clone(), msg("strategy.copy_from", "Copy from {market}").replace("{market}", &market(app, l))))
        .collect();
    let presets = app.backtest_presets(&form.strategy).into_iter().map(|q| (format!("p:{}", q.id), msg("strategy.preset_named", "Preset: {name}").replace("{name}", &q.name)));
    let others: Vec<_> = others.into_iter().chain(presets).collect();
    let defaults = msg("strategy.defaults", "Script defaults").to_string();
    let chosen = others.iter().find(|o| o.0 == form.from).map_or_else(|| defaults.clone(), |o| o.1.clone());
    let opened = form.open.as_deref() == Some("");
    let mut choices = vec![(defaults, form.from.is_empty(), send(StrategyMsg::From(String::new())))];
    choices.extend(others.iter().map(|o| (o.1.clone(), o.0 == form.from, send(StrategyMsg::From(o.0.clone())))));
    let from = controls::popover(
        container(controls::select_face(&chosen, 190.0, opened, send(StrategyMsg::OpenList((!opened).then(String::new))), p)).height(28),
        opened.then(|| controls::select_list(choices, 190.0, p)),
        send(StrategyMsg::OpenList(None)),
    );
    let strong = |label: &'a str| text(label).size(13).font(semibold()).color(p.bright);
    let inputs = row![strong(msg("strategy.inputs", "Inputs")), Space::new().width(Length::Fill), text(msg("strategy.start_from", "Start from")).size(13).color(p.bright), from]
        .spacing(8)
        .align_y(Alignment::Center);

    let note = |words: String| -> Element<'a, Message> { text(words).size(12).color(p.text_muted).into() };
    let mut fields = Column::new().spacing(6);
    match &form.schema {
        None => fields = fields.push(note(msg("strategy.reading", "Reading the inputs…").into())),
        Some(Err(e)) => fields = fields.push(text(e.as_str()).size(12).color(p.down_text)),
        Some(Ok(schema)) if schema.is_empty() => fields = fields.push(note(msg("strategy.no_inputs", "This strategy has no inputs.").into())),
        Some(Ok(schema)) => {
            let mut group = "";
            for spec in schema {
                let Some(row) = input_row(form, spec, p) else { continue };
                if let Some(g) = spec.group.as_deref()
                    && g != group
                {
                    fields = fields.push(text(g).size(11).color(p.text_muted));
                    group = g;
                }
                fields = fields.push(row);
            }
        }
    }

    let size_head = row![
        strong(msg("strategy.size_head", "Order size & pyramiding")),
        Space::new().width(Length::Fill),
        container(controls::segmented(
            &[(false, msg("strategy.size.shared", "Shared")), (true, msg("strategy.size.custom", "Custom"))],
            form.sizing.is_some(),
            |v| send(StrategyMsg::SizeSource(v)),
            p,
        ))
        .width(122),
    ]
    .align_y(Alignment::Center);
    let size: Element<'a, Message> = match &form.sizing {
        Some(z) => {
            let opened = form.open.as_deref() == Some("size");
            sizing_fields(
                z,
                (&form.size_typed.0, &form.size_typed.1),
                Some((opened, send(StrategyMsg::OpenList(Some("size".into()))), send(StrategyMsg::OpenList(None)))),
                |next| send(StrategyMsg::Size(next)),
                |field, text| send(StrategyMsg::SizeTyped(field.into(), text)),
                p,
            )
        }
        None => {
            let shared = &s.canvas.shared;
            let words = if shared.from_script {
                msg("strategy.shared_script", "Shared: the script's own size, pyramiding {pyramiding}.").into()
            } else {
                msg("strategy.shared_size", "Shared: {size} {unit}, pyramiding {pyramiding}.").replace("{size}", &shared.size.to_string()).replace("{unit}", sizing_label(shared.sizing))
            };
            note(words.replace("{pyramiding}", &shared.pyramiding.to_string()))
        }
    };

    let mut body = column![inputs, scrollable(fields).height(Length::Shrink).direction(controls::scrollbar()).style(controls::scroll_style(p)), size_head, size].spacing(12);
    if form.link.is_none() && app.platform.trades() {
        let start = row![
            strong(msg("strategy.start_head", "Start")),
            Space::new().width(Length::Fill),
            container(controls::segmented(
                &[(false, msg("strategy.state.paused", "Paused")), (true, msg("strategy.state.live", "Live"))],
                form.live,
                |v| send(StrategyMsg::StartHow(v)),
                p,
            ))
            .width(122),
        ]
        .align_y(Alignment::Center);
        let words = if form.live {
            msg("strategy.start_live_note", "Real orders from the next bar close, after you confirm.")
        } else {
            msg("strategy.start_paused_note", "Shows its signals on the chart and sends no orders.")
        };
        body = body.push(start).push(note(words.into()));
    }
    let yes = if form.link.is_some() { msg("strategy.apply", "Apply") } else { msg("strategy.link", "Link") };
    let body = column![body, footer(yes, Some(send(StrategyMsg::Apply)), false, p)].spacing(14).padding(16);
    dialog(app, title, body.into(), 494.0, window, p)
}

/// Hands its content the pointer only while it is over it; a release still arrives, to end a drag.
struct Within<'a>(Element<'a, Message>);

impl<'a> Widget<Message, iced::Theme, iced::Renderer> for Within<'a> {
    fn tag(&self) -> tree::Tag {
        self.0.as_widget().tag()
    }

    fn state(&self) -> tree::State {
        self.0.as_widget().state()
    }

    fn children(&self) -> Vec<Tree> {
        self.0.as_widget().children()
    }

    fn diff(&self, tree: &mut Tree) {
        self.0.as_widget().diff(tree);
    }

    fn size(&self) -> Size<Length> {
        self.0.as_widget().size()
    }

    fn layout(&mut self, tree: &mut Tree, renderer: &iced::Renderer, limits: &layout::Limits) -> layout::Node {
        self.0.as_widget_mut().layout(tree, renderer, limits)
    }

    fn operate(&mut self, tree: &mut Tree, layout: Layout<'_>, renderer: &iced::Renderer, operation: &mut dyn Operation) {
        self.0.as_widget_mut().operate(tree, layout, renderer, operation);
    }

    fn update(&mut self, tree: &mut Tree, event: &iced::Event, layout: Layout<'_>, cursor: mouse::Cursor, renderer: &iced::Renderer, clipboard: &mut dyn Clipboard, shell: &mut Shell<'_, Message>, viewport: &Rectangle) {
        let release = matches!(event, iced::Event::Mouse(mouse::Event::ButtonReleased(_)));
        let cursor = if release || cursor.is_over(layout.bounds()) { cursor } else { mouse::Cursor::Unavailable };
        self.0.as_widget_mut().update(tree, event, layout, cursor, renderer, clipboard, shell, viewport);
    }

    fn draw(&self, tree: &Tree, renderer: &mut iced::Renderer, theme: &iced::Theme, style: &renderer::Style, layout: Layout<'_>, cursor: mouse::Cursor, viewport: &Rectangle) {
        let cursor = if cursor.is_over(layout.bounds()) { cursor } else { mouse::Cursor::Unavailable };
        self.0.as_widget().draw(tree, renderer, theme, style, layout, cursor, viewport);
    }

    fn mouse_interaction(&self, tree: &Tree, layout: Layout<'_>, cursor: mouse::Cursor, viewport: &Rectangle, renderer: &iced::Renderer) -> mouse::Interaction {
        if !cursor.is_over(layout.bounds()) {
            return mouse::Interaction::None;
        }
        self.0.as_widget().mouse_interaction(tree, layout, cursor, viewport, renderer)
    }
}
