use std::cell::RefCell;
use std::sync::Arc;
use std::time::{Duration, Instant};

use iced::mouse::{self, Button, Cursor, ScrollDelta};
use iced::widget::canvas::{Action, Cache, Canvas, Event, Frame, Geometry, Program};
use iced::{Element, Length, Point, Rectangle, Renderer, Size, Theme, keyboard, window};
use zentra_core::{ChartEngine, CrosshairMode};
use zentra_drawings::{Controller, Input, Mods, Pt};

use crate::drawings_layer::{ink_name, draw_finished, draw_live, draw_moving, drawing_chart};
use crate::layout::{ChartGeometry, HitZone};
use crate::marks::{self, MarkInput, Marks};
use crate::painters::{
    draw_bid_ask, draw_last_price, draw_kept_marks, draw_selection_axes, draw_volume, draw_axes_layer, draw_bg_and_grid_layer, draw_hud, draw_overlay_lines_layer, draw_series_layer,
};
use crate::motion::{Animation, Motion};
use crate::palette::ChartPalette;
use crate::study;

/// Current pointer crosshair state in canvas coordinates and data space.
#[derive(Debug, Clone, PartialEq)]
pub struct CrosshairState {
    pub visible: bool,
    pub x: f32,
    pub y: f32,
    pub pane_id: String,
    pub bar_index: Option<usize>,
    pub time_ms: Option<i64>,
    pub price: Option<f64>,
}

impl Default for CrosshairState {
    fn default() -> Self {
        Self {
            visible: false,
            x: 0.0,
            y: 0.0,
            pane_id: "main".to_string(),
            bar_index: None,
            time_ms: None,
            price: None,
        }
    }
}

/// Interactive events emitted by `chart_canvas`.
#[derive(Debug, Clone, PartialEq)]
pub enum ChartInteraction {
    PanPlot {
        delta_x: f32,
        delta_y: f32,
        plot_width: f32,
        plot_height: f32,
    },
    PanPane {
        pane_id: String,
        delta_x: f32,
        delta_y: f32,
        plot_width: f32,
        plot_height: f32,
    },
    ZoomTime {
        factor: f64,
        anchor_x: f32,
        plot_width: f32,
    },
    ZoomPrice {
        pane_id: String,
        factor: f64,
        anchor_ratio: f64,
    },
    ResetPriceScale {
        pane_id: String,
    },
    FitContent {
        plot_width: f32,
    },
    /// A double click on the time axis: back to the newest bars at their usual width.
    DefaultView,
    /// A double click on a pane: it fills the chart, or the others come back.
    MaximizePane {
        pane_id: String,
    },
    /// A double click on a divider: the panes beside it get the same height.
    EvenPanes {
        divider_index: usize,
    },
    /// The pointer came onto the price axis of the price pane.
    AxisHovered,
    ResizeDivider {
        divider_index: usize,
        delta_y: f32,
        plot_height: f32,
    },
    CrosshairMoved(CrosshairState),
    CrosshairLeft,
    /// A press on the chart that neither drawings nor the crosshair report.
    Pressed { hide_crosshair: bool },
    /// The button that dragged the chart came up.
    Released,
    /// The canvas was laid out at a new plot size.
    Resized { plot_width: f32, plot_height: f32 },
    /// Pointer input for the drawings, with the crosshair move it replaces.
    Drawing {
        input: Input,
        size: Size,
        crosshair: Option<CrosshairState>,
    },
    /// Pointer input on a trading line.
    Mark(MarkInput),
    /// The right button on a pane, with the price there on the price pane.
    Menu { price: Option<f64>, at: zentra_drawings::Pt },
    /// The right button on a price axis.
    AxisMenu { pane_id: String },
    /// The right button on the time axis.
    TimeMenu,
}

/// What the line under the chart bar shows: whether the market is open, and the prices and the
/// change of the bar under the pointer.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StatusLine {
    pub market: bool,
    pub prices: bool,
    pub change: bool,
}

impl Default for StatusLine {
    fn default() -> Self {
        Self { market: true, prices: true, change: true }
    }
}

/// The view when the button went down. A drag is counted from there: one that ran past a limit
/// comes back only where the pointer does.
#[derive(Debug, Clone)]
pub(crate) struct Grab {
    time: zentra_core::TimeScale,
    stretches: Vec<f32>,
    /// Pixels moved, and by how much the time scale was zoomed, so far.
    moved: (f32, f32),
    zoomed: f64,
    /// Where the last step of the drag left the view.
    left: (f64, f64),
}

impl Grab {
    fn new(engine: &ChartEngine) -> Self {
        Self { time: engine.time_scale.clone(), stretches: engine.panes.stretches(), moved: (0.0, 0.0), zoomed: 1.0, left: time_of(engine) }
    }

    /// Counts from the view as it is now when something else changed it, such as the wheel.
    fn follow(&mut self, engine: &ChartEngine, other: bool) {
        if other || self.left != time_of(engine) {
            (self.time, self.moved.0, self.zoomed) = (engine.time_scale.clone(), 0.0, 1.0);
        }
    }
}

fn time_of(engine: &ChartEngine) -> (f64, f64) {
    (engine.time_scale.bar_spacing, engine.time_scale.right_offset)
}

/// Fits the prices to the bars now in view, and notes for the drag under way where that left it.
fn settle(engine: &mut ChartEngine, grab: &mut Option<Grab>, size: (f32, f32)) {
    engine.auto_fit_scales(size.0, size.1);
    if let Some(g) = grab {
        g.left = time_of(engine);
    }
}

/// Moves the bars sideways, from where a drag began if one is under way.
fn pan_time(engine: &mut ChartEngine, grab: &mut Option<Grab>, dx: f32) {
    let mut total = dx;
    if let Some(g) = grab {
        g.follow(engine, g.zoomed != 1.0);
        g.moved.0 += dx;
        total = g.moved.0;
        engine.time_scale = g.time.clone();
    }
    engine.time_scale.pan_px(total);
}

/// The key of volume in [`ChartViewState::z`].
pub const VOLUME: &str = "volume";

/// The indicators behind the candles, or those in front of them, from the back. Panes under the
/// price have no candles: theirs all come with the front ones.
fn draw_stack(frame: &mut Frame, engine: &ChartEngine, view: &ChartViewState, geom: &ChartGeometry, front: bool) {
    enum Item<'a> {
        Volume,
        Plots(&'a zentra_core::ActiveIndicator),
        Shapes(&'a Arc<zentra_indicators::Output>),
    }
    // Volume lies over the candles whatever its place in the legend. The studies with a sheet of
    // their own lie under everything else, or over volume too.
    let sheet = |item: &Item<'_>, z: f64| match item {
        Item::Volume => 2,
        Item::Shapes(out) if out.macros.is_some() || out.profiles.is_some() => if z >= 0.0 { 3 } else { 0 },
        _ => 1,
    };
    let here = |pane: &str, z: f64, item: &Item<'_>| if pane == "main" { (z >= 0.0 || matches!(item, Item::Volume)) == front } else { front };
    let mut items: Vec<(f64, &str, Item<'_>)> = Vec::new();
    if view.volume {
        items.push((view.z_of(VOLUME), "main", Item::Volume));
    }
    items.extend(engine.indicators.list().iter().filter(|i| i.visible).map(|i| (view.z_of(&i.instance_id), i.pane_id.as_str(), Item::Plots(i))));
    items.extend(view.studies.iter().map(|(instance, out)| (view.z_of(instance), "main", Item::Shapes(out))));
    items.extend(view.script_shapes.iter().map(|(pane, instance, out)| (view.z_of(instance), pane.as_str(), Item::Shapes(out))));
    items.retain(|(z, pane, item)| here(pane, *z, item));
    items.sort_by(|a, b| sheet(&a.2, a.0).cmp(&sheet(&b.2, b.0)).then(a.0.total_cmp(&b.0)));
    for (_, pane, item) in items {
        match item {
            Item::Volume => draw_volume(frame, engine, geom, &view.palette),
            Item::Plots(ind) => crate::painters::draw_plots(frame, ind, engine, geom, &view.palette),
            Item::Shapes(out) => {
                study::draw_under(frame, engine, geom, pane, &view.palette, std::slice::from_ref(out));
                study::draw_over(frame, engine, geom, pane, &view.palette, std::slice::from_ref(out));
            }
        }
    }
}

/// View-layer state holding ordered `canvas::Cache` buffers, crosshair state, and palette.
pub struct ChartViewState {
    pub motion: Motion,
    pub(crate) anim: Animation,
    pub(crate) grab: Option<Grab>,
    pub bg_cache: Cache,
    pub series_cache: Cache,
    pub axes_cache: Cache,
    pub overlay_lines_cache: Cache,
    pub overlay_hud_cache: Cache,
    pub crosshair: CrosshairState,
    /// The pointer is on the price axis of the price pane.
    pub axis_hover: bool,
    /// The chart and what stands on it.
    pub palette: ChartPalette,
    /// The interface around it: the theme without the chart's own colours.
    pub ui: ChartPalette,
    /// Physical per logical pixel of the window this chart is in.
    pub scale_factor: f32,
    pub last_plot_size: (f32, f32),
    pub drawings: Controller,
    /// Finished drawings; rebuilt when they or the chart under them change.
    pub drawings_cache: Cache,
    pub behind_cache: Cache,
    drawn: RefCell<(u64, Option<String>)>,
    /// Crosshair of a linked chart: a time, and a price when it shows the same market.
    pub ghost: Option<(i64, Option<f64>)>,
    /// The drawing being placed on a linked chart.
    pub visitor: Option<zentra_drawings::Drawing>,
    /// A click picks the bar a replay starts from.
    pub picking: bool,
    pub watermark: bool,
    /// Volume bars under the price.
    pub volume: bool,
    /// The time the last bar's countdown is measured from; set it with [`ChartViewState::set_clock`].
    clock_ms: Option<i64>,
    clock_cache: Cache,
    spread_cache: Cache,
    /// Indicator names and values in the legend.
    pub legend: (bool, bool),
    pub status: StatusLine,
    /// How far the ask stands above the last price; set while both have their lines.
    pub spread: Option<f64>,
    /// The chart's symbol and timeframe stand above its legend; the chart in use has its bar there.
    pub titled: bool,
    /// The legend is folded away.
    pub folded: bool,
    /// What Zentra's indicators drew.
    pub studies: Vec<(String, Arc<zentra_indicators::Output>)>,
    /// What scripts drew, each on the pane of its id.
    pub script_shapes: Vec<(String, String, Arc<zentra_indicators::Output>)>,
    /// Where each indicator lies, by instance: under 0 behind the candles, else in front of them;
    /// a higher one covers a lower one. Volume goes by [`VOLUME`].
    pub z: std::collections::BTreeMap<String, f64>,
    pub under_cache: Cache,
    pub over_cache: Cache,
    /// Trading lines and closed trades; set them with [`ChartViewState::set_marks`].
    pub marks: Marks,
    marks_cache: Cache,
}

impl Default for ChartViewState {
    fn default() -> Self {
        Self::new(ChartPalette::dark())
    }
}

impl ChartViewState {
    /// What the controls on the chart read: its inks, with lines strong enough to outline them.
    pub fn on_chart(&self) -> ChartPalette {
        ChartPalette { border: self.ui.border, ..self.palette }
    }

    pub fn new(palette: ChartPalette) -> Self {
        Self {
            motion: Motion::default(),
            anim: Animation::default(),
            grab: None,
            bg_cache: Cache::default(),
            series_cache: Cache::default(),
            axes_cache: Cache::default(),
            overlay_lines_cache: Cache::default(),
            overlay_hud_cache: Cache::default(),
            crosshair: CrosshairState::default(),
            axis_hover: false,
            palette,
            ui: palette,
            scale_factor: 1.0,
            last_plot_size: (800.0, 400.0),
            drawings: Controller::default(),
            drawings_cache: Cache::default(),
            behind_cache: Cache::default(),
            drawn: RefCell::default(),
            ghost: None,
            visitor: None,
            picking: false,
            watermark: false,
            volume: false,
            clock_ms: None,
            clock_cache: Cache::default(),
            spread_cache: Cache::default(),
            legend: (true, true),
            status: StatusLine::default(),
            titled: false,
            spread: None,
            folded: false,
            studies: Vec::new(),
            script_shapes: Vec::new(),
            z: Default::default(),
            under_cache: Cache::default(),
            over_cache: Cache::default(),
            marks: Marks::default(),
            marks_cache: Cache::default(),
        }
    }

    pub fn z_of(&self, instance: &str) -> f64 {
        self.z.get(instance).copied().unwrap_or(-1.0)
    }

    /// Clears all static and overlay caches (use when bars, indicators, scales, or theme change).
    pub fn invalidate_base(&self) {
        self.clock_cache.clear();
        self.spread_cache.clear();
        self.under_cache.clear();
        self.over_cache.clear();
        self.marks_cache.clear();
        self.bg_cache.clear();
        self.drawings_cache.clear();
        self.behind_cache.clear();
        self.series_cache.clear();
        self.axes_cache.clear();
        self.overlay_lines_cache.clear();
        self.overlay_hud_cache.clear();
    }

    /// Redraws the countdown, and only it.
    pub fn set_clock(&mut self, ms: i64) {
        if self.clock_ms != Some(ms) {
            self.clock_ms = Some(ms);
            self.clock_cache.clear();
        }
    }

    pub fn set_spread(&mut self, spread: Option<f64>) {
        if self.spread != spread {
            self.spread = spread;
            self.spread_cache.clear();
        }
    }

    /// Redraws the trading lines, and only when they changed.
    pub fn set_marks(&mut self, marks: Marks) {
        if self.marks != marks {
            self.marks = marks;
            self.marks_cache.clear();
        }
    }

    /// Clears the overlay caches: all a move of the pointer changes.
    pub fn invalidate_overlay(&self) {
        self.overlay_lines_cache.clear();
        self.overlay_hud_cache.clear();
    }
}

/// Applies a `ChartInteraction` event to `engine` and `view`, invalidating only the necessary cache.
pub fn apply_interaction(engine: &mut ChartEngine, view: &mut ChartViewState, event: ChartInteraction) {
    crate::motion::apply(engine, view, event);
}

pub(crate) fn apply_now(
    engine: &mut ChartEngine,
    view: &mut ChartViewState,
    event: ChartInteraction,
) {
    use ChartInteraction as I;
    if matches!(event, I::PanPlot { .. } | I::PanPane { .. } | I::ZoomTime { .. } | I::ZoomPrice { .. } | I::Pressed { .. } | I::MaximizePane { .. } | I::DefaultView) {
        view.drawings.drop_ruler();
    }
    match &event {
        I::Pressed { .. } | I::Drawing { input: Input::Down { .. }, .. } => view.grab = Some(Grab::new(engine)),
        I::Released | I::Drawing { input: Input::Up { .. }, .. } => view.grab = None,
        _ => {}
    }
    match event {
        ChartInteraction::Released => {}
        ChartInteraction::PanPlot {
            delta_x,
            delta_y,
            plot_width,
            plot_height,
        } => {
            view.last_plot_size = (plot_width, plot_height);
            pan_time(engine, &mut view.grab, delta_x);
            let panes = engine.panes.compute_bounds(plot_height);
            let main_h = panes.first().map(|p| p.height).unwrap_or(plot_height);
            let main_scale = engine.price_scale_mut("main");
            if !main_scale.auto_scale {
                main_scale.pan(delta_y, main_h);
            }
            settle(engine, &mut view.grab, (plot_width, plot_height));
            view.invalidate_base();
        }
        ChartInteraction::PanPane {
            pane_id,
            delta_x,
            delta_y,
            plot_width,
            plot_height,
        } => {
            view.last_plot_size = (plot_width, plot_height);
            pan_time(engine, &mut view.grab, delta_x);
            let panes = engine.panes.compute_bounds(plot_height);
            let pane_h = panes
                .iter()
                .find(|p| p.id == pane_id)
                .map(|p| p.height)
                .unwrap_or(plot_height);
            let scale = engine.price_scale_mut(&pane_id);
            if !scale.auto_scale {
                scale.pan(delta_y, pane_h);
            }
            settle(engine, &mut view.grab, (plot_width, plot_height));
            view.invalidate_base();
        }
        ChartInteraction::ZoomTime {
            factor,
            anchor_x,
            plot_width,
        } => {
            view.last_plot_size.0 = plot_width;
            let count = engine.display_bars_ref().len();
            let mut factor = factor;
            if let Some(g) = &mut view.grab {
                g.follow(engine, g.moved.0 != 0.0);
                g.zoomed *= factor;
                factor = g.zoomed;
                engine.time_scale = g.time.clone();
            }
            engine.time_scale.zoom_at(factor, anchor_x, count, plot_width);
            settle(engine, &mut view.grab, (plot_width, view.last_plot_size.1));
            view.invalidate_base();
        }
        ChartInteraction::ZoomPrice {
            pane_id,
            factor,
            anchor_ratio,
        } => {
            let scale = engine.price_scale_mut(&pane_id);
            scale.zoom(factor, anchor_ratio);
            view.invalidate_base();
        }
        ChartInteraction::ResetPriceScale { pane_id } => {
            let scale = engine.price_scale_mut(&pane_id);
            scale.auto_scale = true;
            engine.auto_fit_scales(view.last_plot_size.0, view.last_plot_size.1);
            view.invalidate_base();
        }
        ChartInteraction::FitContent { plot_width } => {
            view.last_plot_size.0 = plot_width;
            let count = engine.display_bars_ref().len();
            engine.time_scale.fit_content(count, plot_width);
            engine.price_scale_mut("main").auto_scale = true;
            engine.auto_fit_scales(plot_width, view.last_plot_size.1);
            view.invalidate_base();
        }
        ChartInteraction::ResizeDivider {
            divider_index,
            delta_y,
            plot_height,
        } => {
            view.last_plot_size.1 = plot_height;
            let mut moved = delta_y;
            if let Some(g) = &mut view.grab {
                g.moved.1 += delta_y;
                moved = g.moved.1;
                engine.panes.set_stretches(&g.stretches);
            }
            engine.panes.resize_divider(divider_index, moved, plot_height);
            view.invalidate_base();
        }
        ChartInteraction::MaximizePane { pane_id } => {
            engine.panes.toggle_maximize(&pane_id);
            engine.auto_fit_scales(view.last_plot_size.0, view.last_plot_size.1);
            view.invalidate_base();
        }
        ChartInteraction::EvenPanes { divider_index } => {
            engine.panes.even(divider_index);
            view.invalidate_base();
        }
        ChartInteraction::AxisHovered => {
            view.axis_hover = true;
            view.crosshair.visible = false;
            view.invalidate_overlay();
        }
        ChartInteraction::Pressed { hide_crosshair } => {
            if hide_crosshair {
                view.crosshair.visible = false;
                view.invalidate_overlay();
            }
        }
        ChartInteraction::Resized { plot_width, plot_height } => {
            view.last_plot_size = (plot_width, plot_height);
            engine.auto_fit_scales(plot_width, plot_height);
            view.invalidate_base();
        }
        ChartInteraction::CrosshairMoved(state) => {
            view.crosshair = state;
            view.axis_hover = false;
            view.invalidate_overlay();
        }
        ChartInteraction::CrosshairLeft => {
            view.crosshair.visible = false;
            view.axis_hover = false;
            view.invalidate_overlay();
        }
        ChartInteraction::Drawing {
            input,
            size,
            crosshair,
        } => {
            let geom =
                ChartGeometry::compute(size, &engine.panes, engine.options.price_scale_position);
            view.last_plot_size = (geom.plot_width, geom.plot_height);
            view.drawings.manager.ink = Some(ink_name(view.palette.bg));
            view.drawings.handle(&drawing_chart(engine, &geom), input);
            if let Input::Move { pos, .. } = input {
                view.axis_hover = on_main_axis(&geom, geom.hit_test(pos.x as f32, pos.y as f32).as_ref());
            }
            match crosshair {
                Some(state) => view.crosshair = state,
                None => view.crosshair.visible = false,
            }
            view.invalidate_overlay();
        }
        // The app's to act on.
        ChartInteraction::Mark(_)
        | ChartInteraction::Menu { .. }
        | ChartInteraction::AxisMenu { .. }
        | ChartInteraction::TimeMenu
        | ChartInteraction::DefaultView => {}
    }
}

fn on_main_axis(geom: &ChartGeometry, zone: Option<&HitZone>) -> bool {
    matches!(zone, Some(HitZone::PriceAxis { pane_index }) if geom.pane(*pane_index).is_some_and(|p| p.id == "main"))
}

/// Constructs the GPU-accelerated multi-pane `iced` chart canvas widget.
pub fn chart_canvas<'a, Message: 'a>(
    engine: &'a ChartEngine,
    view: &'a ChartViewState,
    on_interaction: impl Fn(ChartInteraction) -> Message + 'a,
) -> Element<'a, Message> {
    let program = ChartProgram {
        engine,
        view,
        on_interaction: Box::new(on_interaction),
    };
    let mut layers = iced::widget::stack![Canvas::new(program).width(Length::Fill).height(Length::Fill)];
    // One canvas writes all its text over all its fills, so a tag cannot cover the text under
    // it. Each kind of tag gets a canvas of its own.
    for tags in [Tags::Marked, Tags::BidAsk, Tags::LastPrice, Tags::Drawings, Tags::Lines, Tags::Crosshair, Tags::Marks] {
        layers = layers.push(Canvas::new(TagProgram { engine, view, tags }).width(Length::Fill).height(Length::Fill));
    }
    layers.width(Length::Fill).height(Length::Fill).into()
}

/// The tags on the axes, from the lowest to the highest.
#[derive(Clone, Copy)]
enum Tags {
    /// Handles and readouts of the selected drawings.
    Marked,
    BidAsk,
    LastPrice,
    Drawings,
    /// The crosshair's own lines, over the readouts of the drawings.
    Lines,
    /// With the figures of the bar under it.
    Crosshair,
    /// The trading lines: nothing crosses the words of their tags.
    Marks,
}

struct TagProgram<'a> {
    engine: &'a ChartEngine,
    view: &'a ChartViewState,
    tags: Tags,
}

impl<Message> Program<Message> for TagProgram<'_> {
    type State = ();

    fn draw(&self, _: &(), renderer: &Renderer, _: &Theme, bounds: Rectangle, cursor: Cursor) -> Vec<Geometry> {
        let (engine, view, size) = (self.engine, self.view, bounds.size());
        let geom = geometry_in(engine, view, bounds);
        vec![match self.tags {
            Tags::Marked => {
                let mut frame = Frame::new(renderer, size);
                draw_live(&mut frame, &drawing_chart(engine, &geom), &view.drawings, &view.palette);
                frame.into_geometry()
            }
            Tags::BidAsk => view.spread_cache.draw(renderer, size, |frame| {
                draw_bid_ask(frame, engine, &geom, &view.palette, view.spread);
            }),
            Tags::LastPrice => view.clock_cache.draw(renderer, size, |frame| {
                draw_last_price(frame, engine, &geom, &view.palette, view.clock_ms);
            }),
            Tags::Drawings => {
                let drawings = &view.drawings;
                let mut frame = Frame::new(renderer, size);
                let alone = drawings.manager.selected().filter(|_| drawings.manager.selected_ids().len() == 1);
                if let Some(d) = drawings.dragged_id().and_then(|id| drawings.manager.get(id)).or(alone).filter(|d| d.visible) {
                    draw_selection_axes(&mut frame, engine, &geom, d, &view.palette, &drawings.cache);
                }
                // The marks a drawing keeps on the axis stand on the selection's band.
                draw_kept_marks(&mut frame, engine, &geom, drawings.manager.all(), &view.palette, &drawings.cache);
                frame.into_geometry()
            }
            Tags::Lines => view.overlay_lines_cache.draw(renderer, size, |frame| {
                let mut palette = view.palette;
                // Another chart's crosshair is dimmer than one's own.
                if !view.crosshair.visible {
                    palette.crosshair = palette.crosshair.scale_alpha(0.55);
                }
                draw_overlay_lines_layer(frame, engine, &geom, &shown_crosshair(engine, view, &geom), &palette);
            }),
            Tags::Crosshair => view.overlay_hud_cache.draw(renderer, size, |frame| {
                draw_hud(frame, engine, &geom, &shown_crosshair(engine, view, &geom), &view.palette, view.status, view.titled);
            }),
            Tags::Marks => {
                let lines = view.marks_cache.draw(renderer, size, |frame| marks::draw(frame, engine, &geom, &view.palette, &view.marks));
                let Some(at) = cursor.position_in(bounds).filter(|_| !view.marks.lines.is_empty()) else { return vec![lines] };
                let mut frame = Frame::new(renderer, size);
                marks::hover(&mut frame, engine, &geom, &view.marks, at, view.palette.halo);
                return vec![lines, frame.into_geometry()];
            }
        }]
    }
}

fn geometry_in(engine: &ChartEngine, view: &ChartViewState, bounds: Rectangle) -> ChartGeometry {
    let mut geom = ChartGeometry::compute(bounds.size(), &engine.panes, engine.options.price_scale_position);
    geom.pixels = crate::layout::PixelGrid::new(view.scale_factor, (bounds.x, bounds.y));
    geom
}

/// The chart's crosshair, or a linked chart's unless the pointer is here.
fn shown_crosshair<'a>(engine: &ChartEngine, view: &'a ChartViewState, geom: &ChartGeometry) -> std::borrow::Cow<'a, CrosshairState> {
    match view.ghost.filter(|_| !view.crosshair.visible) {
        Some((time_ms, price)) => std::borrow::Cow::Owned(ghost_crosshair(engine, geom, time_ms, price)),
        None => std::borrow::Cow::Borrowed(&view.crosshair),
    }
}

/// How dark the bars after the picked one go while picking; a rewind darkens them fully.
const PICK_SHADE: f32 = 0.6;

struct ChartProgram<'a, Message> {
    engine: &'a ChartEngine,
    view: &'a ChartViewState,
    on_interaction: Box<dyn Fn(ChartInteraction) -> Message + 'a>,
}

#[derive(Debug, Default)]
enum DragKind {
    #[default]
    None,
    PanPlot,
    PanPane { pane_id: String },
    ZoomPriceAxis { pane_id: String },
    ZoomTimeAxis,
    ResizeDivider { index: usize },
    /// A trading line, held since this height.
    Mark { from_y: f32 },
}

#[derive(Debug, Default)]
struct LocalState {
    drag: DragKind,
    last_cursor: Option<Point>,
    last_click: Option<(Instant, HitZone, Point)>,
    mods: Mods,
    /// Last pointer position while a press that drawings were told about is held.
    drawing_press: Option<Pt>,
    /// The pointer is on the line between two panes.
    on_divider: bool,
    started: Option<Instant>,
}

/// Crosshair for a pointer over a pane's plot.
pub fn crosshair_at(engine: &ChartEngine, geom: &ChartGeometry, pos: Point) -> Option<CrosshairState> {
    let pane_index = match geom.hit_test(pos.x, pos.y)? {
        HitZone::Plot { pane_index } => pane_index,
        // The line between two panes belongs to the one the pointer is on.
        HitZone::Divider { index } if pos.x >= geom.plot_x && pos.x <= geom.plot_x + geom.plot_width => {
            index + usize::from(pos.y >= geom.pane(index + 1)?.top)
        }
        _ => return None,
    };
                let pane = geom.pane(pane_index)?;
                let display_bars = engine.display_bars_ref();
                let bar_count = display_bars.len();

                let raw_idx = engine.time_scale.x_to_index(
                    pos.x - geom.plot_x,
                    bar_count,
                    geom.plot_width,
                );
                // Also right of the newest bar, where the next ones will come.
                let slot = raw_idx.round();
                let last = bar_count.checked_sub(1);
                let bar_index = last.map(|last| slot.clamp(0.0, last as f64) as usize);
                let snap_x = match last {
                    Some(_) => geom.plot_x + engine.time_scale.index_to_x(slot, bar_count, geom.plot_width),
                    None => pos.x,
                };
                let time_ms = bar_index.and_then(|i| {
                    let beyond = (slot - i as f64) as i64 * zentra_core::timeframe_to_ms(&engine.timeframe);
                    Some(display_bars.get(i)?.time_ms + beyond)
                });

                let scale = engine
                    .price_scales
                    .get(&pane.id)
                    .cloned()
                    .unwrap_or_default();
                let mut snap_y = pos.y;
                let mut price = Some(scale.y_to_price(pos.y, pane.top, pane.height));

                if engine.options.crosshair_mode == CrosshairMode::Magnet
                    && pane.id == "main"
                    && let Some(idx) = bar_index
                    && let Some(bar) = display_bars.get(idx)
                {
                    let candidates = [bar.open, bar.high, bar.low, bar.close];
                    let mut best_p = bar.close;
                    let mut best_y = scale.price_to_y(best_p, pane.top, pane.height);
                    let mut best_dist = (best_y - pos.y).abs();
                    for &c in &candidates {
                        let cy = scale.price_to_y(c, pane.top, pane.height);
                        let d = (cy - pos.y).abs();
                        if d < best_dist {
                            best_dist = d;
                            best_p = c;
                            best_y = cy;
                        }
                    }
                    snap_y = best_y;
                    price = Some(best_p);
                }

    Some(CrosshairState {
        visible: true,
        x: snap_x,
        y: snap_y,
        pane_id: pane.id.clone(),
        bar_index,
        time_ms,
        price,
    })
}

fn ghost_crosshair(engine: &ChartEngine, geom: &ChartGeometry, time_ms: i64, price: Option<f64>) -> CrosshairState {
    let bars = engine.display_bars_ref();
    // The bar holding the time; nothing is shown outside the bars on screen.
    let index = bars.partition_point(|b| b.time_ms <= time_ms).checked_sub(1);
    let inside = bars.last().is_some_and(|b| time_ms <= b.time_ms);
    let Some(index) = index.filter(|_| inside) else { return CrosshairState::default() };
    let x = geom.plot_x + engine.time_scale.index_to_x(index as f64, bars.len(), geom.plot_width);
    let y = price
        .zip(geom.pane_by_id("main"))
        .and_then(|(p, pane)| engine.price_scales.get("main").map(|s| s.price_to_y(p, pane.top, pane.height)));
    CrosshairState {
        visible: true,
        x,
        // Without a price the horizontal line stays off the chart.
        y: y.unwrap_or(0.0),
        pane_id: "main".to_string(),
        bar_index: Some(index),
        time_ms: Some(bars[index].time_ms),
        price,
    }
}

fn pan_drag(geom: &ChartGeometry, pane_index: usize) -> DragKind {
    let pane_id = geom
        .pane(pane_index)
        .map(|p| p.id.clone())
        .unwrap_or_else(|| "main".to_string());
    if pane_id == "main" {
        DragKind::PanPlot
    } else {
        DragKind::PanPane { pane_id }
    }
}

impl<'a, Message> Program<Message> for ChartProgram<'a, Message> {
    type State = LocalState;

    fn update(
        &self,
        state: &mut Self::State,
        event: &Event,
        bounds: Rectangle,
        cursor: Cursor,
    ) -> Option<Action<Message>> {
        let geom = ChartGeometry::compute(
            bounds.size(),
            &self.engine.panes,
            self.engine.options.price_scale_position,
        );

        match event {
            Event::Keyboard(keyboard::Event::ModifiersChanged(m)) => {
                state.mods = Mods {
                    shift: m.shift(),
                    ctrl: m.command(),
                    alt: m.alt(),
                };
                None
            }
            // A release lost to another window ends the drag on the next move.
            Event::Window(window::Event::Unfocused) => {
                state.drawing_press = None;
                if matches!(state.drag, DragKind::Mark { .. }) {
                    return None;
                }
                state.drag = DragKind::None;
                self.view.grab.is_some().then(|| Action::publish((self.on_interaction)(ChartInteraction::Released)))
            }
            Event::Window(window::Event::RedrawRequested(_))
                if self.view.last_plot_size != (geom.plot_width, geom.plot_height) =>
            {
                Some(Action::publish((self.on_interaction)(ChartInteraction::Resized {
                    plot_width: geom.plot_width,
                    plot_height: geom.plot_height,
                })))
            }
            Event::Mouse(mouse_event) => match mouse_event {
                mouse::Event::ButtonPressed(Button::Left) => {
                    let pos = cursor.position_in(bounds)?;
                    let zone = geom.hit_test(pos.x, pos.y)?;

                    if let Some((i, part)) = marks::hit(self.engine, &geom, &self.view.marks, pos, self.view.palette.halo) {
                        state.drag = DragKind::Mark { from_y: pos.y };
                        state.last_cursor = None;
                        state.last_click = None;
                        let key = self.view.marks.lines[i].key.clone();
                        let price = marks::price_at(self.engine, &geom, pos.y).0;
                        let input = MarkInput::Down { key, part, price };
                        return Some(Action::publish((self.on_interaction)(ChartInteraction::Mark(input))).and_capture());
                    }

                    // Double-click detection (350ms window)
                    let now = Instant::now();
                    let drawings = &self.view.drawings;
                    let at = Pt { x: f64::from(pos.x), y: f64::from(pos.y) };
                    // Drawings read their own double clicks.
                    let free = !matches!(zone, HitZone::Plot { .. })
                        || !(state.mods.shift || state.mods.ctrl || drawings.busy())
                            && drawings.hit(&drawing_chart(self.engine, &geom), at).is_none();
                    if let Some((prev_time, prev_zone, prev_pos)) = &state.last_click
                        && free
                        && now.duration_since(*prev_time) < Duration::from_millis(350)
                        && *prev_zone == zone
                        && prev_pos.distance(pos) < 5.0
                    {
                        state.last_click = None;
                        state.drag = DragKind::None;
                        match zone {
                            HitZone::PriceAxis { pane_index } => {
                                if let Some(p) = geom.pane(pane_index) {
                                    return Some(Action::publish((self.on_interaction)(
                                        ChartInteraction::ResetPriceScale {
                                            pane_id: p.id.clone(),
                                        },
                                    )));
                                }
                            }
                            HitZone::TimeAxis => {
                                return Some(Action::publish((self.on_interaction)(ChartInteraction::DefaultView)));
                            }
                            HitZone::Divider { index } => {
                                return Some(Action::publish((self.on_interaction)(ChartInteraction::EvenPanes { divider_index: index })));
                            }
                            HitZone::Plot { pane_index } if geom.panes.len() > 1 => {
                                let pane_id = geom.pane(pane_index)?.id.clone();
                                return Some(Action::publish((self.on_interaction)(ChartInteraction::MaximizePane { pane_id })));
                            }
                            HitZone::Plot { .. } => {}
                        }
                    } else {
                        state.last_click = Some((now, zone.clone(), pos));
                    }

                    state.last_cursor = Some(pos);
                    if let HitZone::Plot { .. } = zone
                        && (drawings.wants_moves() || state.mods.shift || state.mods.ctrl)
                    {
                        let used = drawings.would_use(&drawing_chart(self.engine, &geom), at, state.mods);
                        state.drawing_press = Some(at);
                        state.drag = match &zone {
                            _ if used => DragKind::None,
                            HitZone::Plot { pane_index } => pan_drag(&geom, *pane_index),
                            _ => DragKind::None,
                        };
                        let start = *state.started.get_or_insert(now);
                        let input = Input::Down {
                            pos: at,
                            mods: state.mods,
                            at_ms: now.duration_since(start).as_millis() as u64,
                        };
                        return Some(
                            Action::publish((self.on_interaction)(ChartInteraction::Drawing {
                                input,
                                size: bounds.size(),
                                crosshair: None,
                            }))
                            .and_capture(),
                        );
                    }
                    state.drag = match zone {
                        HitZone::Plot { pane_index } => pan_drag(&geom, pane_index),
                        HitZone::PriceAxis { pane_index } => {
                            let pane_id = geom
                                .pane(pane_index)
                                .map(|p| p.id.clone())
                                .unwrap_or_else(|| "main".to_string());
                            DragKind::ZoomPriceAxis { pane_id }
                        }
                        HitZone::Divider { index } => DragKind::ResizeDivider { index },
                        HitZone::TimeAxis => DragKind::ZoomTimeAxis,
                    };
                    Some(Action::publish((self.on_interaction)(ChartInteraction::Pressed {
                        hide_crosshair: !matches!(state.drag, DragKind::None) && self.view.crosshair.visible,
                    })))
                }
                mouse::Event::ButtonPressed(button @ (Button::Right | Button::Middle)) => {
                    let pos = cursor.position_in(bounds)?;
                    let zone = geom.hit_test(pos.x, pos.y)?;
                    let at = Pt { x: f64::from(pos.x), y: f64::from(pos.y) };
                    let publish = |i: ChartInteraction| Some(Action::publish((self.on_interaction)(i)).and_capture());
                    let to_drawings = |input: Input| publish(ChartInteraction::Drawing { input, size: bounds.size(), crosshair: crosshair_at(self.engine, &geom, pos) });
                    if *button == Button::Middle {
                        return if let HitZone::Plot { .. } = zone { to_drawings(Input::Erase { pos: at }) } else { None };
                    }
                    let pane = |index: usize| geom.pane(index).map(|p| p.id.clone());
                    match zone {
                        // Back to the pointer; that click opens no menu.
                        HitZone::Plot { .. } if self.view.drawings.busy() => to_drawings(Input::Cancel),
                        HitZone::Plot { pane_index } => {
                            let main = pane(pane_index)? == "main";
                            let price = main.then(|| marks::price_at(self.engine, &geom, pos.y).0);
                            Some(Action::publish((self.on_interaction)(ChartInteraction::Menu { price, at })))
                        }
                        HitZone::PriceAxis { pane_index } => publish(ChartInteraction::AxisMenu { pane_id: pane(pane_index)? }),
                        HitZone::TimeAxis if pos.x >= geom.price_axis_x && pos.x <= geom.price_axis_x + geom.price_axis_width => {
                            publish(ChartInteraction::AxisMenu { pane_id: "main".to_string() })
                        }
                        HitZone::TimeAxis => publish(ChartInteraction::TimeMenu),
                        HitZone::Divider { .. } => None,
                    }
                }
                mouse::Event::ButtonReleased(Button::Left) => {
                    if let DragKind::Mark { .. } = state.drag {
                        state.drag = DragKind::None;
                        return Some(Action::publish((self.on_interaction)(ChartInteraction::Mark(MarkInput::Up))));
                    }
                    let dragged = !matches!(std::mem::take(&mut state.drag), DragKind::None);
                    state.last_cursor = None;
                    let Some(last) = state.drawing_press.take() else {
                        return dragged.then(|| Action::publish((self.on_interaction)(ChartInteraction::Released)));
                    };
                    let pos = cursor.position().map_or(last, |p| Pt {
                        x: f64::from(p.x - bounds.x),
                        y: f64::from(p.y - bounds.y),
                    });
                    Some(Action::publish((self.on_interaction)(
                        ChartInteraction::Drawing {
                            input: Input::Up {
                                pos,
                                mods: state.mods,
                            },
                            size: bounds.size(),
                            crosshair: None,
                        },
                    )))
                }
                mouse::Event::CursorMoved { position } => {
                    if let DragKind::Mark { from_y } = state.drag {
                        let y = position.y - bounds.y;
                        let (price, per_px) = marks::price_at(self.engine, &geom, y);
                        let input = MarkInput::Move { price, dy: y - from_y, per_px };
                        return Some(Action::publish((self.on_interaction)(ChartInteraction::Mark(input))));
                    }
                    // A drag goes on outside the chart, until the button comes up.
                    let pos = Point::new(position.x - bounds.x, position.y - bounds.y);
                    if !matches!(state.drag, DragKind::None)
                        && let Some(prev) = state.last_cursor
                    {
                        let dx = pos.x - prev.x;
                        let dy = pos.y - prev.y;
                        state.last_cursor = Some(pos);

                        match &state.drag {
                            DragKind::PanPlot => {
                                return Some(Action::publish((self.on_interaction)(
                                    ChartInteraction::PanPlot {
                                        delta_x: dx,
                                        delta_y: dy,
                                        plot_width: geom.plot_width,
                                        plot_height: geom.plot_height,
                                    },
                                )));
                            }
                            DragKind::PanPane { pane_id } => {
                                return Some(Action::publish((self.on_interaction)(
                                    ChartInteraction::PanPane {
                                        pane_id: pane_id.clone(),
                                        delta_x: dx,
                                        delta_y: dy,
                                        plot_width: geom.plot_width,
                                        plot_height: geom.plot_height,
                                    },
                                )));
                            }
                            DragKind::ZoomPriceAxis { pane_id } => {
                                let factor = (f64::from(dy) * 0.004).exp();
                                return Some(Action::publish((self.on_interaction)(
                                    ChartInteraction::ZoomPrice {
                                        pane_id: pane_id.clone(),
                                        factor,
                                        anchor_ratio: 0.5,
                                    },
                                )));
                            }
                            DragKind::ZoomTimeAxis => {
                                return Some(Action::publish((self.on_interaction)(
                                    ChartInteraction::ZoomTime {
                                        factor: (f64::from(-dx) * 0.004).exp(),
                                        anchor_x: geom.plot_width,
                                        plot_width: geom.plot_width,
                                    },
                                )));
                            }
                            DragKind::ResizeDivider { index } => {
                                return Some(Action::publish((self.on_interaction)(
                                    ChartInteraction::ResizeDivider {
                                        divider_index: *index,
                                        delta_y: dy,
                                        plot_height: geom.plot_height,
                                    },
                                )));
                            }
                            DragKind::None | DragKind::Mark { .. } => {}
                        }
                    }

                    // Drawing input, also outside the canvas while the button is held.
                    let drawings = &self.view.drawings;
                    let at = Pt {
                        x: f64::from(position.x - bounds.x),
                        y: f64::from(position.y - bounds.y),
                    };
                    let inside = cursor.position_in(bounds).is_some();
                    let held = state.drawing_press.is_some() && matches!(state.drag, DragKind::None);
                    if drawings.wants_moves()
                        && matches!(state.drag, DragKind::None)
                        && (held || inside)
                    {
                        if held {
                            state.drawing_press = Some(at);
                        }
                        let crosshair = cursor
                            .position_in(bounds)
                            .and_then(|p| crosshair_at(self.engine, &geom, p));
                        return Some(Action::publish((self.on_interaction)(
                            ChartInteraction::Drawing {
                                input: Input::Move {
                                    pos: at,
                                    mods: state.mods,
                                    pressed: held,
                                },
                                size: bounds.size(),
                                crosshair,
                            },
                        )));
                    }

                    let on = cursor.position_in(bounds).and_then(|p| geom.hit_test(p.x, p.y));
                    let was = std::mem::replace(&mut state.on_divider, matches!(on, Some(HitZone::Divider { .. })));
                    let tracked = self.view.crosshair.visible || self.view.axis_hover;
                    let Some(pos) = cursor.position_in(bounds) else {
                        if tracked {
                            return Some(Action::publish((self.on_interaction)(
                                ChartInteraction::CrosshairLeft,
                            )));
                        }
                        return None;
                    };

                    // Crosshair tracking
                    match crosshair_at(self.engine, &geom, pos) {
                        Some(found) => Some(Action::publish((self.on_interaction)(
                            ChartInteraction::CrosshairMoved(found),
                        ))),
                        None if on_main_axis(&geom, geom.hit_test(pos.x, pos.y).as_ref()) => {
                            (!self.view.axis_hover).then(|| Action::publish((self.on_interaction)(ChartInteraction::AxisHovered)))
                        }
                        None if tracked => Some(Action::publish(
                            (self.on_interaction)(ChartInteraction::CrosshairLeft),
                        )),
                        None => (was != state.on_divider).then(Action::request_redraw),
                    }
                }
                mouse::Event::CursorLeft => {
                    if !matches!(state.drag, DragKind::None) {
                        return None;
                    }
                    if self.view.crosshair.visible || self.view.axis_hover {
                        Some(Action::publish((self.on_interaction)(
                            ChartInteraction::CrosshairLeft,
                        )))
                    } else {
                        None
                    }
                }
                mouse::Event::WheelScrolled { delta } => {
                    let pos = cursor.position_in(bounds)?;
                    // In notches; a touchpad's pixels are counted into them.
                    let (x, y) = match delta {
                        ScrollDelta::Lines { x, y } => (*x, *y),
                        ScrollDelta::Pixels { x, y } => (*x / 100.0, *y / 100.0),
                    };
                    let (plot_width, plot_height) = (geom.plot_width, geom.plot_height);
                    let publish = |i: ChartInteraction| Some(Action::publish((self.on_interaction)(i)).and_capture());
                    if let HitZone::PriceAxis { pane_index } = geom.hit_test(pos.x, pos.y)? {
                        if y == 0.0 {
                            return None;
                        }
                        let pane_id = geom.pane(pane_index)?.id.clone();
                        return publish(ChartInteraction::ZoomPrice { pane_id, factor: (f64::from(-y) * 0.1).exp(), anchor_ratio: 0.5 });
                    }
                    // Sideways, or with Shift, the wheel moves through time.
                    let sideways = x.abs() > y.abs();
                    let pan = if sideways { x } else { y };
                    if pan != 0.0 && (sideways || state.mods.shift) {
                        return publish(ChartInteraction::PanPlot { delta_x: pan * 100.0, delta_y: 0.0, plot_width, plot_height });
                    }
                    if y == 0.0 {
                        return None;
                    }
                    let anchor_x = if state.mods.ctrl { (pos.x - geom.plot_x).clamp(0.0, plot_width) } else { plot_width };
                    publish(ChartInteraction::ZoomTime { factor: (f64::from(y) * 0.2).exp(), anchor_x, plot_width })
                }
                _ => None,
            },
            _ => None,
        }
    }

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        cursor: Cursor,
    ) -> Vec<Geometry> {
        let size = bounds.size();
        let geom = geometry_in(self.engine, self.view, bounds);

        let bg_geo = self.view.bg_cache.draw(renderer, size, |frame| {
            draw_bg_and_grid_layer(frame, self.engine, &geom, &self.view.palette);
            if self.view.watermark {
                frame.fill_text(iced::widget::canvas::Text {
                    content: self.engine.symbol.ticker.clone(),
                    position: Point::new(geom.plot_x + geom.plot_width / 2.0, geom.plot_height / 2.0),
                    color: crate::palette::with_alpha(self.view.palette.text, 0.08),
                    size: (geom.plot_width / 9.0).min(72.0).into(),
                    align_x: iced::alignment::Horizontal::Center.into(),
                    align_y: iced::alignment::Vertical::Center,
                    font: crate::TABULAR,
                    ..Default::default()
                });
            }
        });

        let whole = Rectangle::new(Point::ORIGIN, size);
        // The bars come in from the left, with everything on them.
        let shown = self.view.anim.reveal.map_or(whole, |t| Rectangle::new(Point::new(geom.plot_x, 0.0), Size::new(geom.plot_width * t, geom.plot_height)));
        let layer = |cache: &Cache, draw: &dyn Fn(&mut Frame)| cache.draw(renderer, size, |frame| if shown == whole { draw(frame) } else { frame.with_clip(shown, draw) });
        let under_geo = layer(&self.view.under_cache, &|frame| draw_stack(frame, self.engine, self.view, &geom, false));
        let series_geo = layer(&self.view.series_cache, &|frame| draw_series_layer(frame, self.engine, &geom, &self.view.palette));
        let over_geo = layer(&self.view.over_cache, &|frame| draw_stack(frame, self.engine, self.view, &geom, true));

        let axes_geo = self.view.axes_cache.draw(renderer, size, |frame| {
            draw_axes_layer(
                frame,
                self.engine,
                &geom,
                &self.view.palette,
            );
        });

        let drawings = &self.view.drawings;
        let key = (drawings.manager.revision() + drawings.manager.stamp(), drawings.dragged_id().map(str::to_string));
        if *self.view.drawn.borrow() != key {
            self.view.behind_cache.clear();
            self.view.drawings_cache.clear();
            *self.view.drawn.borrow_mut() = key;
        }
        let chart = drawing_chart(self.engine, &geom);
        let behind = self.view.behind_cache.draw(renderer, size, |frame| draw_finished(frame, &chart, drawings, &self.view.palette, false));
        let over = self.view.drawings_cache.draw(renderer, size, |frame| draw_finished(frame, &chart, drawings, &self.view.palette, true));
        let mut moving = Frame::new(renderer, size);
        draw_moving(&mut moving, &chart, drawings, self.view.visitor.as_ref(), &self.view.palette);
        // While a start bar is picked, a line on the one under the pointer and the bars after it dimmed;
        // then the line rides that bar to its place while they fade out.
        let bars = self.engine.display_bars_ref().len();
        let hovered = || {
            let at = cursor.position_in(bounds).filter(|p| self.view.picking && p.x >= geom.plot_x && p.x <= geom.plot_x + geom.plot_width && p.y <= geom.plot_height)?;
            let slot = self.engine.time_scale.x_to_index(at.x - geom.plot_x, bars, geom.plot_width).round();
            (slot >= 0.0 && bars > 0).then(|| (slot.min((bars - 1) as f64), PICK_SHADE))
        };
        let rewind = self.view.anim.rewind.map(|r| (r.index as f64, PICK_SHADE + (1.0 - PICK_SHADE) * r.progress()));
        if let Some((slot, shade)) = rewind.or_else(hovered) {
            let left = geom.plot_x + self.engine.time_scale.index_to_x(slot, bars, geom.plot_width) + self.engine.time_scale.bar_spacing as f32 / 2.0;
            let right = geom.plot_x + geom.plot_width;
            moving.fill_rectangle(Point::new(left, 0.0), Size::new((right - left).max(0.0), geom.plot_height), self.view.palette.bg.scale_alpha(shade));
            if left < right {
                moving.fill_rectangle(Point::new((left - 1.0).round(), 0.0), Size::new(2.0, geom.plot_height), self.view.ui.accent);
            }
        }
        // The line between two panes lights up under the pointer.
        let mut grip = Frame::new(renderer, size);
        if let Some(HitZone::Divider { index }) = cursor.position_in(bounds).and_then(|p| geom.hit_test(p.x, p.y)) {
            let y = geom.panes[index + 1].top.round();
            for (half, alpha) in [(4.0, 0.1), (1.0, 0.55)] {
                grip.fill_rectangle(Point::new(0.0, y - half), Size::new(geom.width, half * 2.0), self.view.palette.text.scale_alpha(alpha));
            }
        }

        vec![
            bg_geo,
            behind,
            under_geo,
            series_geo,
            over_geo,
            over,
            moving.into_geometry(),
            axes_geo,
            grip.into_geometry(),
        ]
    }

    fn mouse_interaction(
        &self,
        state: &Self::State,
        bounds: Rectangle,
        cursor: Cursor,
    ) -> mouse::Interaction {
        match &state.drag {
            DragKind::ZoomPriceAxis { .. } => return mouse::Interaction::ResizingVertically,
            DragKind::ZoomTimeAxis => return mouse::Interaction::ResizingHorizontally,
            DragKind::ResizeDivider { .. } => return mouse::Interaction::ResizingRow,
            DragKind::PanPlot | DragKind::PanPane { .. } => return mouse::Interaction::Crosshair,
            DragKind::None | DragKind::Mark { .. } => {}
        }
        if self.view.picking && cursor.is_over(bounds) {
            return mouse::Interaction::ResizingColumn;
        }
        let geom = ChartGeometry::compute(
            bounds.size(),
            &self.engine.panes,
            self.engine.options.price_scale_position,
        );
        match cursor.position_in(bounds).and_then(|p| geom.hit_test(p.x, p.y)) {
            Some(HitZone::Plot { .. }) => {}
            Some(HitZone::PriceAxis { .. }) => return mouse::Interaction::ResizingVertically,
            Some(HitZone::TimeAxis) => return mouse::Interaction::ResizingHorizontally,
            Some(HitZone::Divider { .. }) => return mouse::Interaction::ResizingRow,
            None => return mouse::Interaction::default(),
        }
        if let Some((i, part)) = cursor.position_in(bounds).and_then(|p| marks::hit(self.engine, &geom, &self.view.marks, p, self.view.palette.halo)) {
            let line = &self.view.marks.lines[i];
            return match part {
                "" if line.drag || line.grab_line => mouse::Interaction::ResizingVertically,
                "" => mouse::Interaction::Idle,
                "tp+" | "sl+" | "send" => mouse::Interaction::ResizingVertically,
                _ => mouse::Interaction::Pointer,
            };
        }
        match self.view.drawings.cursor() {
            zentra_drawings::Cursor::Cross => mouse::Interaction::Crosshair,
            zentra_drawings::Cursor::Hand => mouse::Interaction::Pointer,
            zentra_drawings::Cursor::Text => mouse::Interaction::Text,
            zentra_drawings::Cursor::Move => mouse::Interaction::Move,
            zentra_drawings::Cursor::ResizeX => mouse::Interaction::ResizingHorizontally,
            zentra_drawings::Cursor::ResizeY => mouse::Interaction::ResizingVertically,
            zentra_drawings::Cursor::ResizeDown => mouse::Interaction::ResizingDiagonallyDown,
            zentra_drawings::Cursor::ResizeUp => mouse::Interaction::ResizingDiagonallyUp,
            zentra_drawings::Cursor::Default => mouse::Interaction::Crosshair,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use zentra_core::{Ohlcv, SymbolInfo};

    fn make_engine() -> ChartEngine {
        let mut engine = ChartEngine::new(
            SymbolInfo {
                ticker: "EURUSD".to_string(),
                description: None,
                exchange: None,
                price_precision: 5,
                tick_size: 0.00001,
            },
            "60",
        );
        let bars: Vec<Ohlcv> = (0..50)
            .map(|i| {
                let p = 1.0800 + (i as f64) * 0.0005;
                Ohlcv {
                    time_ms: 1_700_000_000_000 + i * 3_600_000,
                    open: p,
                    high: p + 0.0010,
                    low: p - 0.0008,
                    close: p + 0.0003,
                    volume: 100.0,
                }
            })
            .collect();
        engine.set_bars(bars);
        engine.auto_fit_scales(800.0, 400.0);
        engine
    }

    #[test]
    fn a_wheel_turned_during_a_drag_keeps_its_zoom() {
        let mut engine = ChartEngine::new(SymbolInfo::default(), "60");
        engine.set_bars((0..500).map(|i| Ohlcv { time_ms: i * 3_600_000, open: 100.0, high: 102.0, low: 98.0, close: 101.0, volume: 1.0 }).collect());
        let mut view = ChartViewState::default();
        let mut send = |i| {
            apply_interaction(&mut engine, &mut view, i);
            time_of(&engine)
        };
        let pan = |dx| ChartInteraction::PanPlot { delta_x: dx, delta_y: 0.0, plot_width: 800.0, plot_height: 400.0 };
        let wheel = || ChartInteraction::ZoomTime { factor: 0.8, anchor_x: 800.0, plot_width: 800.0 };
        let (spacing, _) = send(ChartInteraction::Pressed { hide_crosshair: false });
        let (_, held) = send(pan(50.0));
        assert!((send(wheel()).1 - held).abs() < 1e-9, "the wheel goes on from where the drag is");
        for _ in 0..3 {
            assert!((send(pan(10.0)).0 / spacing - 0.8).abs() < 1e-9, "the drag leaves the zoom alone");
        }
        // The view was set while the button is down: the next step starts from there.
        let (now, at) = send(ChartInteraction::FitContent { plot_width: 800.0 });
        let after = send(pan(-10.0));
        assert_eq!(after.0, now);
        assert!((after.1 - at - 10.0 / now).abs() < 1e-9, "{after:?}");
    }

    #[test]
    fn apply_interaction_pan_zoom_fit_reset_and_crosshair() {
        let mut engine = make_engine();
        let mut view = ChartViewState::default();

        let initial_offset = engine.time_scale.right_offset;
        apply_interaction(
            &mut engine,
            &mut view,
            ChartInteraction::PanPlot {
                delta_x: 45.0,
                delta_y: 0.0,
                plot_width: 800.0,
                plot_height: 400.0,
            },
        );
        assert!(engine.time_scale.right_offset < initial_offset);

        let initial_spacing = engine.time_scale.bar_spacing;
        apply_interaction(
            &mut engine,
            &mut view,
            ChartInteraction::ZoomTime {
                factor: 1.5,
                anchor_x: 400.0,
                plot_width: 800.0,
            },
        );
        assert!(engine.time_scale.bar_spacing > initial_spacing);

        apply_interaction(
            &mut engine,
            &mut view,
            ChartInteraction::ZoomPrice {
                pane_id: "main".to_string(),
                factor: 1.4,
                anchor_ratio: 0.5,
            },
        );
        assert!(!engine.price_scales["main"].auto_scale);

        apply_interaction(
            &mut engine,
            &mut view,
            ChartInteraction::ResetPriceScale {
                pane_id: "main".to_string(),
            },
        );
        assert!(engine.price_scales["main"].auto_scale);

        apply_interaction(
            &mut engine,
            &mut view,
            ChartInteraction::FitContent { plot_width: 800.0 },
        );
        assert_eq!(engine.time_scale.right_offset, 1.0);

        apply_interaction(
            &mut engine,
            &mut view,
            ChartInteraction::CrosshairMoved(CrosshairState {
                visible: true,
                x: 200.0,
                y: 120.0,
                pane_id: "main".to_string(),
                bar_index: Some(10),
                time_ms: Some(1_700_036_000_000),
                price: Some(1.0850),
            }),
        );
        assert!(view.crosshair.visible);

        apply_interaction(&mut engine, &mut view, ChartInteraction::CrosshairLeft);
        assert!(!view.crosshair.visible);
    }

    #[test]
    fn apply_interaction_resize_divider() {
        let mut engine = make_engine();
        engine.panes.add_pane("rsi_1", 0.35);
        let mut view = ChartViewState::default();

        let before = engine.panes.panes()[0].stretch;
        apply_interaction(
            &mut engine,
            &mut view,
            ChartInteraction::ResizeDivider {
                divider_index: 0,
                delta_y: 40.0,
                plot_height: 400.0,
            },
        );
        assert!(engine.panes.panes()[0].stretch > before);
    }
}
