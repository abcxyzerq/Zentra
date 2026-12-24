//! Drawings for the demo screens.

use super::*;

impl App {
    /// One drawing of `id` at the clicks of the reference pictures (window pixels).
    pub(crate) fn demo_tool(&mut self, id: &str) {
        const CLICKS: [(f64, f64); 7] =
            [(330.0, 560.0), (480.0, 260.0), (620.0, 470.0), (760.0, 220.0), (900.0, 430.0), (1010.0, 300.0), (1100.0, 520.0)];
        let Some(t) = tool(id) else { return };
        let geom = self.chart_geometry();
        let cell: &mut Cell = self;
        let chart = drawing_chart(&cell.engine, &geom);
        let drawings = &mut cell.view_state.drawings;
        drawings.manager.ink = Some(zentra_chart::drawings_layer::ink_name(cell.view_state.palette.bg));
        drawings.set_tool(Some(id));
        // The canvas starts at (44, 37) of the window.
        let count = if t.points == 0 { CLICKS.len() } else { t.points };
        for (i, &(x, y)) in CLICKS.iter().take(count).enumerate() {
            let mut pos = Pt { x: x - 44.0, y: y - 37.0 };
            // The pictures' anchors sit on bar centres.
            if let Some(v) = chart.view("main") {
                pos.x = v.x_of_index(v.index_at_x(pos.x).round());
            }
            drawings.handle(&chart, Input::Down { pos, mods: Mods::default(), at_ms: i as u64 * 1000 });
            drawings.handle(&chart, Input::Up { pos, mods: Mods::default() });
        }
        if t.points == 0 {
            drawings.key(&chart, Key::Enter);
        }
        drawings.take_edit_request();
        self.right_panel = RightPanel::None;
        self.feed_magnifiers(true);
    }

    /// The pointer over the chart as a mouse would move it; see `LaunchOptions::demo_at`.
    pub(crate) fn demo_at(&mut self, acts: &str) {
        let geom = self.chart_geometry();
        let key = self.active.clone();
        let send = |app: &mut App, input: Input, x: f64, y: f64| {
            let crosshair = zentra_chart::crosshair_at(&app.engine, &geom, iced::Point::new(x as f32, y as f32));
            let size = iced::Size::new(geom.width, geom.height);
            let _ = app.chart_input(key.clone(), ChartInteraction::Drawing { input, size, crosshair });
        };
        for (i, act) in acts.split(';').enumerate() {
            let Some((kind, at)) = act.split_once(':') else { continue };
            if kind == "map" {
                // The rest names the file.
                let _ = std::fs::write(acts.split_once("map:").map_or("", |a| a.1), self.drawing_map());
                break;
            }
            if kind == "t" {
                self.view_state.drawings.set_tool(Some(tool(at).map_or("trendline", |t| t.id)));
                continue;
            }
            if kind == "o" {
                // The settings of what is selected, on the tab of that number.
                let _ = self.update(Message::Drawing(DrawingMsg::OpenSettings));
                let tabs = self.view_state.drawings.manager.selected().map(|d| crate::state::drawing_app::rows::tabs(&d.tool)).unwrap_or_default();
                if let Some(&tab) = at.parse::<usize>().ok().and_then(|i| tabs.get(i)) {
                    let _ = self.update(Message::Drawing(DrawingMsg::SettingsTab(tab)));
                }
                continue;
            }
            if kind == "g" {
                // The list of a group of the rail, or the magnet's after them.
                let list = at.parse::<usize>().ok().and_then(|i| [Group::Lines, Group::Fibonacci, Group::Patterns, Group::Trading, Group::Shapes, Group::Annotations, Group::Icons].get(i).copied());
                let _ = self.update(Message::Drawing(list.map_or(DrawingMsg::OpenMagnet, DrawingMsg::OpenGroup)));
                continue;
            }
            if kind == "e" {
                // The words under the toolbar, or typed on the chart; the rest is typed.
                let place = self.view_state.drawings.manager.selected().filter(|_| at.starts_with('!')).map(|d| d.id.clone());
                match place {
                    Some(id) => self.open_editor(zentra_drawings::controller::EditRequest { id, new: false }),
                    None => {
                        let _ = self.update(Message::Drawing(DrawingMsg::EditText));
                    }
                }
                continue;
            }
            if kind == "p" {
                // One of the open dialog's lists: its key, or the template menu.
                use crate::state::drawing_app::Popover;
                let which = if at == "templates" { Popover::Templates } else { Popover::Dialog(String::from(at).leak()) };
                let _ = self.update(Message::Drawing(DrawingMsg::Popover(which)));
                continue;
            }
            let n: Vec<f64> = at.split(',').filter_map(|v| v.parse().ok()).collect();
            let [x, y, to @ ..] = n.as_slice() else { continue };
            // The canvas starts at (44, 37) of the window.
            let at = |x: f64, y: f64| Pt { x: x - 44.0, y: y - 37.0 };
            let (from, mods) = (at(*x, *y), Mods::default());
            send(self, Input::Move { pos: from, mods, pressed: false }, from.x, from.y);
            if kind != "h" {
                send(self, Input::Down { pos: from, mods, at_ms: i as u64 * 1000 }, from.x, from.y);
            }
            if let [tx, ty, ..] = to {
                let end = at(*tx, *ty);
                for step in 1..=8 {
                    let t = f64::from(step) / 8.0;
                    let pos = Pt { x: from.x + (end.x - from.x) * t, y: from.y + (end.y - from.y) * t };
                    send(self, Input::Move { pos, mods, pressed: true }, pos.x, pos.y);
                }
            }
            // A drag with a fifth number keeps the button down.
            if kind == "c" || (kind == "d" && n.len() == 4) {
                let end = if let [tx, ty, ..] = to { at(*tx, *ty) } else { from };
                send(self, Input::Up { pos: end, mods }, end.x, end.y);
            }
        }
    }

    /// What each drawing answers to, for comparing with the reference app: its handles, its box
    /// and the points of a 4 px grid that pick it.
    pub(crate) fn drawing_map(&self) -> String {
        const W: usize = 1290;
        const H: usize = 820;
        let geom = self.chart_geometry();
        let chart = drawing_chart(&self.engine, &geom);
        let c = &self.view_state.drawings;
        let line = |d: &Drawing| {
            let view = chart.view(&d.pane_id);
            let hit = |x: usize, y: usize| {
                let at = Pt { x: x as f64 + 0.5, y: y as f64 + 0.5 };
                if view.as_ref().is_some_and(|v| zentra_drawings::picks(d, v, &c.cache, at, zentra_drawings::BODY_TOLERANCE, false)) { '1' } else { '0' }
            };
            let rows: Vec<String> = (0..H).step_by(4).map(|y| (0..W).step_by(4).map(|x| hit(x, y)).collect()).collect();
            let handles: Vec<[f64; 2]> = c.handles(&chart, d).iter().map(|p| [p.x, p.y]).collect();
            serde_json::json!({"t": d.tool, "h": handles, "b": c.bounds(&chart, d).map(|b| [b.x, b.y, b.w, b.h]), "g": rows.join("|")}).to_string()
        };
        c.manager.all().iter().map(line).collect::<Vec<_>>().join("\n")
    }

    /// Six drawings over the demo bars, with the trend line selected.
    pub(crate) fn add_demo_drawings(&mut self) {
        let bars = self.engine.visible_bars().to_vec();
        if bars.len() < 200 {
            return;
        }
        let n = bars.len();
        let at = |back: usize, price: f64| Anchor { time_ms: bars[n - 1 - back].time_ms, price };
        let low = |back: usize| at(back, bars[n - 1 - back].low);
        let high = |back: usize| at(back, bars[n - 1 - back].high);
        let max = bars.iter().map(|b| b.high).fold(f64::MIN, f64::max);
        let min = bars.iter().map(|b| b.low).fold(f64::MAX, f64::min);
        let span = max - min;
        let entry = at(45, bars[n - 46].close);
        let mut text = Drawing::new("text", vec![at(190, min + span * 0.9)]);
        text.style.text = Some(msg("drawing.demo_text", "Demo drawings").into());
        let list = vec![
            Drawing::new("trendline", vec![low(230), high(150)]),
            Drawing::new("fib-retracement", vec![low(140), high(95)]),
            Drawing::new(
                "position",
                vec![
                    entry,
                    Anchor { time_ms: bars[n - 16].time_ms, price: entry.price - span * 0.12 },
                    Anchor { time_ms: bars[n - 16].time_ms, price: entry.price + span * 0.2 },
                ],
            ),
            Drawing::new("rect", vec![at(85, max - span * 0.1), at(55, max - span * 0.3)]),
            text,
            Drawing::new("anchored-vwap", vec![low(250)]),
        ];
        let manager = &mut self.view_state.drawings.manager;
        let ids: Vec<_> = list.into_iter().filter_map(|d| manager.add(d, None)).collect();
        manager.select(ids.first().map(String::as_str));
        self.right_panel = RightPanel::None;
    }
}
