use iced::widget::{Space, column, container, mouse_area, opaque, pin, responsive, row, stack, text};
use iced::{Alignment, Color, Element, Length, Padding, Point, Size, window};
use zentra_chart::{ChartPalette, chart_canvas};
use zentra_workspace::app::Tab;
use zentra_workspace::grid::Axis;

#[path = "trade_view.rs"]
pub mod trade_view;
#[path = "ui_chart_bar.rs"]
pub(crate) mod chart_bar;
#[path = "chart_controls.rs"]
mod chart_controls;
#[path = "layout_view.rs"]
pub mod layout_view;
#[path = "legend.rs"]
pub mod legend;
#[path = "platform_view.rs"]
pub mod platform_view;
#[path = "ui_header.rs"]
pub mod header;
#[path = "menus.rs"]
pub mod menus;
#[path = "colour_picker.rs"]
pub mod colour_picker;
#[path = "style_card.rs"]
mod style_card;
#[path = "prefs_view.rs"]
pub mod prefs_view;
#[path = "views.rs"]
mod views;
#[path = "indicator_dialog.rs"]
pub mod indicator_dialog;
#[path = "toast.rs"]
mod toast;
#[path = "journal_view.rs"]
pub mod journal_view;
#[path = "backtest_results.rs"]
pub mod backtest_results;
#[path = "backtest_view.rs"]
pub mod backtest_view;
#[path = "strategy_view.rs"]
pub mod strategy_view;
#[path = "script_view.rs"]
pub mod script_view;
#[path = "agent_view.rs"]
mod agent_view;
#[path = "ui_rail.rs"]
mod rail;
#[path = "replay_view.rs"]
mod replay_view;

use crate::icons::button::button;
use crate::drawing_view;
use crate::i18n::msg;
use crate::overlays;
use crate::state::agent_app::{cell_id, grid_id};
use crate::state::{App, Cell, ChartKey, DataSource, Message, RightPanel};
use crate::theme::{chip_button, status_pill};

/// Between the charts of a tab.
const GAP: f32 = 2.0;

/// One window: its tab in front, with the menus and dialogs over it.
pub fn view(app: &App, id: window::Id) -> Element<'_, Message> {
    let started = std::time::Instant::now();
    let out = build(app, id);
    if let Some(bench) = &app.bench {
        bench.view_ns.fetch_add(started.elapsed().as_nanos() as u64, std::sync::atomic::Ordering::Relaxed);
    }
    out
}

fn build(app: &App, id: window::Id) -> Element<'_, Message> {
    let name = app.doc_window(id);
    if let Ok(mut views) = app.agent.views.lock() {
        *views.entry(name.clone()).or_default() += 1;
    }
    let Some(win) = app.doc.windows.iter().find(|w| w.id == name) else {
        return Space::new().into();
    };
    let tab = win.active_tab();
    let key: ChartKey = (tab.id.clone(), tab.workspace.active().id.clone());
    let Some(cell) = app.cells.get(&key) else {
        return Space::new().into();
    };
    let focused = name == app.focus;
    let p = cell.view_state.ui;

    let panel = focused.then(|| match app.right_panel {
        RightPanel::None => None,
        RightPanel::Objects => Some(views::object_tree(app, cell)),
        RightPanel::DataWindow => Some(views::data_window(cell)),
        RightPanel::Trade => Some(trade_view::panel(app, &tab.id, app.panel_width(RightPanel::Trade), p)),
        RightPanel::Account => tab.replay.is_some().then(|| trade_view::account_panel(app, &tab.id, app.panel_width(RightPanel::Account), p)),
        RightPanel::Journal => {
            let height = app.window_size(&name).height - 37.0;
            (!app.journal_covers()).then(|| journal_view::docked(app, height, p))
        }
        RightPanel::Backtest => (!backtest_view::covers(app)).then(|| backtest_view::panel(app, app.panel_width(RightPanel::Backtest), p)),
        RightPanel::Script => {
            let rail = app.rail_width();
            let room = app.window_size(&name).width - rail;
            let width = if app.script_ui.cover { room } else { app.panel_width(RightPanel::Script).min(room - 200.0) };
            Some(script_view::panel(app, width, p))
        }
        RightPanel::Strategies => {
            let rail = app.rail_width();
            let room = app.window_size(&name).width - rail;
            let width = if app.strategies.maximized { room } else { app.panel_width(RightPanel::Strategies).min(room - 200.0) };
            Some(strategy_view::panel(app, width, p))
        }
    });
    let mut chart = stack![grid(app, tab, focused)].width(Length::Fill).height(Length::Fill);
    let home = app.home_in(&name);
    let cover = focused && (app.right_panel == RightPanel::Script && app.script_ui.cover || app.strategies_cover());
    // The message goes over the charts, or over the page that hides them: there only an error shows.
    let hidden = home || cover || focused && (app.journal_covers() || backtest_view::covers(app));
    let shown = app.last_error.as_ref().map(|e| (e, true)).or_else(|| app.notice.as_ref().filter(|_| !hidden).map(|n| (n, false))).filter(|_| !app.agent.capturing);
    let mut toast = shown.map(|(message, bad)| {
        let retry = (bad && app.ports_retry.is_some()).then(|| (msg("error.retry", "Try again"), Message::RetryPorts));
        toast::toast(message, bad, retry, p)
    });
    if let Some(toast) = toast.take_if(|_| !hidden) {
        chart = chart.push(toast);
    }
    let mut main_row = if cover { row![] } else { row![chart] }.width(Length::Fill).height(Length::Fill);
    if let Some(Some(panel)) = panel {
        let resizable = matches!(app.right_panel, RightPanel::Trade | RightPanel::Account | RightPanel::Backtest | RightPanel::Script | RightPanel::Strategies);
        let panel: Element<'_, Message> = if resizable {
            let grip = mouse_area(Space::new().width(6).height(Length::Fill))
                .interaction(iced::mouse::Interaction::ResizingColumn)
                .on_press(Message::PanelGrab(id));
            stack![panel, grip].into()
        } else {
            panel
        };
        main_row = main_row.push(panel);
    }
    let bare = app.rail_hidden || app.tool_of(&tab.id).is_some();
    let corners = if bare { iced::border::radius(8.0) } else { iced::border::right(8.0) };
    let mut body = column![].width(Length::Fill).height(Length::Fill);
    body = body.push(on_sheet(app, main_row, corners, p));
    if let Some(bar) = trade_view::order_bar(app, &tab.id, p).filter(|_| !cover && app.tool_of(&tab.id).is_none()) {
        body = body.push(bar);
    }
    if tab.replay.is_some() && !home && !cover {
        body = body.push(replay_view::replay_bar(app, tab, focused, p));
    }
    let left = if app.tool_of(&tab.id).is_some() {
        Space::new().into()
    } else if app.rail_hidden { rail::collapsed(p) } else { rail::rail(app, cell) };
    // Over the charts the Journal takes everything right of the toolbar.
    if focused && app.journal_covers() {
        let window = app.window_size(&name);
        let used = app.rail_width();
        body = column![on_sheet(app, journal_view::covering(app, Size::new(window.width - used, window.height - 37.0), p), corners, p)];
    }
    if focused && backtest_view::covers(app) {
        let used = app.rail_width();
        body = column![on_sheet(app, backtest_view::panel_size(app, app.window_size(&name), used), corners, p)];
    }
    let page: Element<'_, Message> = if home { on_sheet(app, views::home(app, p), iced::border::radius(8.0), p) } else { 
        // The list of a rail button reaches over the order bar, to the foot of the window.
        let mut right = stack![body].width(Length::Fill).height(Length::Fill);
        if let Some(list) = focused.then(|| drawing_view::tool_list(app)).flatten() {
            right = right.push(list);
        }
        row![left, right].height(Length::Fill).into()
    };
    let root = column![header::header(app, id, &name, tab, p), page].width(Length::Fill).height(Length::Fill);

    // Always a stack, so an opening menu does not rebuild the chart under it.
    let mut layers = stack![behind(app, p), root].width(Length::Fill).height(Length::Fill);
    if focused {
        // The drawing toolbar and dialog float over the whole window; the charts are laid out by then.
        if !home && !cover && app.front_tool().is_none() {
            layers = layers.push(responsive(move |size: Size| {
                let at = app.active_at.get();
                let layers = stack![Space::new().width(Length::Fill).height(Length::Fill)];
                drawing_view::drawing_bar::floating(app, layers, (at.0 + app.rail_width(), at.1 + 37.0), (size.width, size.height)).into()
            }));
        }
        if let Some(menu) = &app.menu {
            layers = layers.push(menus::outside(Message::CloseMenu));
            for (at, content) in menus::layer(app, &name, menu, p) {
                layers = layers.push(place(content, at));
            }
        }
        if !home && app.front_tool().is_none() && app.favorites_place().is_some() {
            // Laid out after the charts, which it centres over.
            layers = layers.push(responsive(move |_| app.favorites_place().map_or_else(|| Space::new().into(), |at| favorites(app, at, p))));
        }
        if let Some(dialog) = backtest_view::dialog(app, &name, p) {
            layers = layers.push(dialog);
        }
        if let Some(dialog) = script_view::dialog(app, &name, p) {
            layers = layers.push(dialog);
        }
        if let Some(dialog) = strategy_view::window_dialog(app, &name, p) {
            layers = layers.push(dialog);
        }
        if let Some(dialog) = views::dialog(app, &name, p) {
            layers = layers.push(dialog);
        }
        if let Some((to, live)) = app.platform_ask {
            layers = layers.push(platform_view::question(to, live, p));
        }
    }
    if let Some(toast) = toast {
        layers = layers.push(toast);
    }
    if app.wheel_window == Some(id)
        && let Some(open) = &app.wheel.open
    {
        layers = layers.push(opaque(overlays::wheel(open, p)));
    }
    if !app.agent.capturing && !app.frames.get(&id).is_some_and(|f| f.maximized) {
        layers = layers.push(crate::state::window_frame::edges(id));
    }
    // While something is dragged the pointer keeps its shape, whatever it passes over.
    if let Some(shape) = app.drag_shape(id) {
        layers = layers.push(mouse_area(Space::new().width(Length::Fill).height(Length::Fill)).interaction(shape));
    }
    Element::from(layers).map(move |m| Message::In(id, Box::new(m)))
}

fn on_sheet<'a>(app: &App, content: impl Into<Element<'a, Message>>, corners: iced::border::Radius, p: ChartPalette) -> Element<'a, Message> {
    container(content).width(Length::Fill).height(Length::Fill).style(crate::theme::sheet(p, corners, app.agent.capturing)).into()
}

/// Halo's smoke, the window's lowest layer. A picture taken of a chart is plain.
fn behind<'a>(app: &App, p: ChartPalette) -> Element<'a, Message> {
    if !p.halo {
        return Space::new().into();
    }
    if app.agent.capturing {
        return container(Space::new()).width(Length::Fill).height(Length::Fill).style(move |_| p.bg.into()).into();
    }
    let light = zentra_chart::ink_on(p.bg) == Color::BLACK;
    let smoke = iced::widget::image(crate::icons::pictures::smoke(light)).width(Length::Fill).height(Length::Fill).content_fit(iced::ContentFit::Cover);
    container(smoke).style(move |_| p.frame.into()).into()
}

/// The starred tools on a bar the user can put anywhere; a tool dragged sideways changes places.
fn favorites<'a>(app: &'a App, at: Point, p: ChartPalette) -> Element<'a, Message> {
    use crate::icons::{controls, glyphs};
    let manager = &app.view_state.drawings.manager;
    let grip = mouse_area(container(glyphs::lit(&glyphs::GRIP, 14.0, p.text.scale_alpha(0.35), p.text_muted, 8.0)).center_x(18).center_y(30))
        .interaction(iced::mouse::Interaction::Grab)
        .on_press(Message::FavBarGrab);
    let mut bar = row![grip].spacing(2).align_y(Alignment::Center);
    for tool in manager.settings.favourites.iter().filter_map(|id| zentra_drawings::tools::tool(id)) {
        let held = app.fav_drag.as_ref().is_some_and(|d| d.moving && d.tool == tool.id);
        let on = manager.tool() == Some(tool.id);
        let (ink, lit) = if held { (p.bright, p.bright) } else if on { (p.accent, p.bright) } else { (p.text, p.bright) };
        let fill = if held { Some(zentra_chart::with_alpha(p.bright, 0.12)) } else { on.then_some(p.accent.scale_alpha(0.16)) };
        let edge = if held { p.accent } else { Color::TRANSPARENT };
        let icon = glyphs::tool(tool.id).map_or_else(|| Space::new().into(), |shape| glyphs::lit(shape, 24.0, ink, lit, 3.0));
        let face = button(container(icon).center(Length::Fill))
            .width(30)
            .height(30)
            .padding(0)
            .style(controls::face(p, fill, ink, edge, 6.0))
            .on_down(Message::FavToolGrab(tool.id))
            .on_press(Message::FavTool(tool.id));
        bar = bar.push(controls::tip(face, crate::state::wheel_app::tool_label(tool), iced::widget::tooltip::Position::Bottom, p));
    }
    let ground = move |_: &iced::Theme| container::Style {
        background: Some(p.bg.into()),
        shadow: iced::Shadow { color: Color::BLACK.scale_alpha(0.5), offset: iced::Vector::new(0.0, 20.0), blur_radius: 60.0 },
        ..controls::popup(p, p.strong, 10.0)(&iced::Theme::Dark)
    };
    place(iced::widget::opaque(container(bar).padding(4).style(ground)), at)
}

#[cfg(test)]
pub(crate) fn settings_dialog(app: &App, p: ChartPalette) -> Element<'_, Message> {
    views::dialog(app, &app.focus, p).expect("an open dialog")
}

pub fn chip<'a>(label: impl text::IntoFragment<'a>, active: bool, message: Option<Message>, p: ChartPalette) -> Element<'a, Message> {
    button(text(label).size(12)).padding([4, 8]).style(chip_button(p, active)).on_press_maybe(message).into()
}

pub fn data_badge(cell: &Cell) -> Option<(&'static str, Color)> {
    let amber = |label| Some((label, cell.view_state.ui.warning));
    if cell.pending_load.is_some() {
        return Some((msg("status.loading", "Loading"), cell.view_state.ui.text_muted));
    }
    match cell.data_source {
        DataSource::Live => None,
        DataSource::DisconnectedReal => amber(msg("status.disconnected", "Disconnected")),
        DataSource::Demo => amber(msg("status.demo", "DEMO DATA")),
        DataSource::Empty => Some((msg("status.waiting", "Waiting for MT5"), cell.view_state.ui.text_muted)),
    }
}

/// The tab's charts, each in its place, and the lines that resize them.
fn grid<'a>(app: &'a App, tab: &'a Tab, focused: bool) -> Element<'a, Message> {
    let charts = responsive(move |size: Size| {
        let ws = &tab.workspace;
        let mut layers = stack![Space::new().width(Length::Fill).height(Length::Fill)];
        let many = ws.charts().len() > 1;
        let ink = app.view_state.ui.text;
        for (id, rect) in ws.visible(size.width, size.height, GAP) {
            let key = (tab.id.clone(), id.to_string());
            let Some(cell) = app.cells.get(&key) else { continue };
            let chart = cell_view(app, cell, key, focused && app.active.1 == id && app.active.0 == tab.id, many);
            let chart = container(chart).id(cell_id(&(tab.id.clone(), id.to_string())));
            layers = layers.push(pin(container(chart).width(rect.w).height(rect.h).clip(true)).x(rect.x).y(rect.y));
            if let Some(target) = app.swap_target(&tab.id, id, cell.view_state.ui) {
                layers = layers.push(pin(container(target).width(rect.w).height(rect.h)).x(rect.x).y(rect.y));
            }
        }
        if ws.maximized().is_none() {
            for s in ws.tracks.splitters(ws.layout(), size.width, size.height, GAP) {
                let length = match s.axis {
                    Axis::Columns => size.width - GAP * (ws.tracks.cols.len() - 1) as f32,
                    Axis::Rows => size.height - GAP * (ws.tracks.rows.len() - 1) as f32,
                };
                // The charts let the sheet through, so the line between them is laid by hand.
                if app.view_state.ui.halo {
                    let line = app.view_state.ui.border;
                    layers = layers.push(pin(container(Space::new()).width(s.rect.w).height(s.rect.h).style(move |_| line.into())).x(s.rect.x).y(s.rect.y));
                }
                let (grip, at) = layout_view::seam(s.axis, s.index, s.rect, length, ink);
                layers = layers.push(pin(grip).x(at.x).y(at.y));
            }
        }
        if focused
            && app.active.0 == tab.id
            && let Some((_, rect)) = ws.visible(size.width, size.height, GAP).into_iter().find(|r| r.0 == app.active.1)
        {
            app.active_at.set((rect.x, rect.y));
            app.grid_width.set(size.width);
        }
        layers.width(Length::Fill).height(Length::Fill).into()
    });
    let ground = app.view_state.ui.over(app.view_state.ui.border);
    // The gaps show the ground.
    container(charts).id(grid_id(&tab.id)).style(move |_| ground.into()).into()
}

fn cell_view<'a>(app: &'a App, cell: &'a Cell, key: ChartKey, active: bool, many: bool) -> Element<'a, Message> {
    let p = cell.view_state.ui;
    let key_tab = key.0.clone();
    let input = key.clone();
    let canvas = chart_canvas(&cell.engine, &cell.view_state, move |i| Message::Cell(input.clone(), i));
    let mut layers = stack![canvas].width(Length::Fill).height(Length::Fill);
    // Bottom left, clear of the legend and the price scale also in a narrow cell.
    if let Some((label, color)) = data_badge(cell).filter(|_| many) {
        let color = cell.view_state.on_chart().readable(color);
        let foot = container(text(label).size(10)).padding([1, 6]).style(status_pill(color));
        let foot = container(foot).height(Length::Fill).align_y(Alignment::End);
        layers = layers.push(foot.padding(Padding { bottom: 30.0, left: 6.0, ..Padding::ZERO }));
    }
    if !cell.view_state.folded {
        layers = layers.push(legend::rows(app, cell, &key));
    }
    let replaying = app.doc.tab(&key_tab).is_some_and(|t| t.replay.is_some());
    layers = layers.push(if cell.view_state.titled {
        chart_bar::title(app, cell, key.clone(), replaying)
    } else {
        chart_bar::chart_bar(app, cell, key.clone(), replaying)
    });
    let indicators = cell.shown_indicators().len() + usize::from(cell.view_state.volume);
    if indicators > 1 && cell.view_state.legend.0 {
        layers = layers.push(legend::fold_button(cell, &key, indicators));
    }
    if let Some(editor) = active.then(|| drawing_view::text_box(app)).flatten() {
        layers = layers.push(editor);
    }
    layers = chart_controls::layers(layers, app, cell, &key, many);
    if !many {
        return layers.into();
    }
    // A ring over the chart in use; a maximised chart has nothing to stand out from.
    let ring = active && app.doc.tab(&key_tab).is_some_and(|t| t.workspace.maximized().is_none());
    if ring {
        let edge = container(Space::new()).width(Length::Fill).height(Length::Fill).style(move |_| container::Style {
            border: iced::Border { color: if p.halo { p.text_muted } else { p.bright }, width: 2.0, radius: 0.0.into() },
            ..container::Style::default()
        });
        layers = layers.push(edge);
    }
    layers.into()
}

/// Where a menu opened by a click at `at` goes.
pub fn place<'a>(content: Element<'a, Message>, at: Point) -> Element<'a, Message> {
    pin(content).x(at.x).y(at.y).into()
}
