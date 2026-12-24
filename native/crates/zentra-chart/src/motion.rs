//! The five animations. They run on the window's own frames, which the app asks for only while
//! one is under way, take their pace from the clock, and end on the exact state an instant
//! change would give.

use std::time::Instant;

use zentra_core::{ChartEngine, Ohlcv};
use zentra_drawings::Input;

use crate::widget::{ChartInteraction, ChartViewState, apply_now};

/// How long the slower charts of the app wait between two frames.
pub const FRAME_MS: u64 = 34;
/// The most one frame moves on: after a stall a glide goes on, it does not leap.
const LONGEST_MS: f32 = 34.0;
// Each of these covers about two thirds of what is left in that time.
const ZOOM_MS: f32 = 70.0;
const SCALE_MS: f32 = 80.0;
const FLING_MS: f32 = 110.0;
const PRICE_MS: f32 = 170.0;
const REVEAL_MS: f32 = 500.0;
const REWIND_MS: f32 = 650.0;
/// Pixels a millisecond: a drag let go slower than this stops where it is.
const SLOWEST: f32 = 0.04;
/// A pointer that rested this long before the button came up was not thrown.
const REST_MS: f32 = 60.0;
/// A live price that changed sooner than this jumps, so easing never runs back to back.
pub const PRICE_GAP_MS: u128 = 600;

/// Which animations are on.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Motion {
    pub zoom: bool,
    pub momentum: bool,
    pub price_scale: bool,
    pub price_changes: bool,
    pub reveal: bool,
}

#[derive(Debug, Default)]
pub struct Animation {
    /// The bar spacing and right offset the view is on its way to.
    zoom: Option<(f64, f64)>,
    /// The minimum and maximum the main price scale is on its way to.
    scale: Option<(f64, f64)>,
    /// From, to, the milliseconds since and how many it takes.
    price: Option<(Ohlcv, Ohlcv, f32, f32)>,
    /// Pixels a millisecond.
    fling: f32,
    /// The speed of the drag under way, smoothed, and when it last moved.
    drag: Option<(f32, Instant)>,
    /// How much of the series has been drawn in.
    pub(crate) reveal: Option<f32>,
    pub(crate) rewind: Option<Rewind>,
}

/// The way to the bar a replay starts from: it moves to where the replay will show it last, while
/// the bars after it fade out.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Rewind {
    /// The bar's place in the series.
    pub index: usize,
    from: f64,
    to: f64,
    t: f32,
}

impl Rewind {
    /// How far it has gone, 0 to 1.
    pub fn progress(&self) -> f32 {
        1.0 - (1.0 - self.t).powi(3)
    }
}

impl Animation {
    pub fn running(&self) -> bool {
        self.zoom.is_some() || self.scale.is_some() || self.price.is_some() || self.fling != 0.0 || self.reveal.is_some() || self.rewind.is_some_and(|r| r.t < 1.0)
    }
}

fn time(engine: &ChartEngine) -> (f64, f64) {
    (engine.time_scale.bar_spacing, engine.time_scale.right_offset)
}

fn range(engine: &ChartEngine) -> (f64, f64) {
    engine.price_scales.get("main").map_or((0.0, 1.0), |s| (s.min, s.max))
}

fn auto(engine: &ChartEngine) -> bool {
    engine.price_scales.get("main").is_some_and(|s| s.auto_scale)
}

fn set_time(engine: &mut ChartEngine, (spacing, offset): (f64, f64)) {
    engine.time_scale.bar_spacing = spacing;
    engine.time_scale.right_offset = offset;
}

fn set_range(engine: &mut ChartEngine, (min, max): (f64, f64)) {
    let scale = engine.price_scale_mut("main");
    (scale.min, scale.max) = (min, max);
}

/// The share of the way left that `ms` cover.
fn share(ms: f32, pace: f32) -> f64 {
    f64::from(1.0 - (-ms / pace).exp())
}

/// One step of a zoom. The offset follows the spacing such that the bar the zoom holds stays put.
fn zoomed(now: (f64, f64), to: (f64, f64), k: f64) -> (f64, f64) {
    let spacing = now.0 * (to.0 / now.0).powf(k);
    let whole = 1.0 / to.0 - 1.0 / now.0;
    let k = if (to.0 / now.0 - 1.0).abs() > 1e-6 { (1.0 / spacing - 1.0 / now.0) / whole } else { k };
    (spacing, now.1 + (to.1 - now.1) * k)
}

/// Bar spacing and right offset, and the ends of the main price scale.
pub type View = ((f64, f64), (f64, f64));

pub fn view_of(engine: &ChartEngine) -> View {
    (time(engine), range(engine))
}

/// Runs an input, and turns the jump it made into a glide where that is switched on.
pub(crate) fn apply(engine: &mut ChartEngine, view: &mut ChartViewState, event: ChartInteraction) {
    use ChartInteraction as I;
    let shown = view_of(engine);
    let now = Instant::now();
    let held = view.grab.is_some();
    match event {
        // A hand on the chart stops it where it is.
        I::Pressed { .. } | I::Drawing { input: Input::Down { .. }, .. } => {
            view.anim.fling = 0.0;
            view.anim.zoom = None;
            view.anim.drag = Some((0.0, now));
        }
        I::PanPlot { delta_x, .. } | I::PanPane { delta_x, .. } if held => {
            let (speed, last) = view.anim.drag.unwrap_or((0.0, now));
            let ms = (now - last).as_secs_f32() * 1000.0;
            // Two moves of one frame are one move.
            let new = delta_x / ms.max(4.0);
            view.anim.drag = Some((speed + (new - speed) * share(ms.max(4.0), 25.0) as f32, now));
        }
        I::Released | I::Drawing { input: Input::Up { .. }, .. } => {
            if let Some((speed, last)) = view.anim.drag.take() {
                let rested = (now - last).as_secs_f32() * 1000.0 > REST_MS;
                if view.motion.momentum && !rested && speed.abs() > SLOWEST {
                    view.anim.fling = speed;
                }
            }
        }
        _ => {}
    }
    let jumps = matches!(event, I::ZoomTime { .. } | I::FitContent { .. });
    let navigates = jumps || matches!(event, I::PanPlot { .. } | I::PanPane { .. } | I::ResetPriceScale { .. });
    if navigates {
        view.anim.fling = 0.0;
        // A new step of the wheel starts from where the last one was heading.
        if let Some(to) = view.anim.zoom.take().filter(|_| jumps) {
            set_time(engine, to);
        }
    }
    // The price scale the reader took hold of is theirs.
    if matches!(event, I::ZoomPrice { .. }) {
        view.anim.scale = None;
    }
    apply_now(engine, view, event);
    if !navigates {
        return;
    }
    // A drag on the time axis follows the pointer.
    if jumps && view.motion.zoom && !held && shown.0 != time(engine) {
        view.anim.zoom = Some(time(engine));
        set_time(engine, shown.0);
    }
    view.ease_scale(engine, shown.1);
}

impl ChartViewState {
    /// Leaves the price scale at `shown` and sends it to where it has just been fitted.
    fn ease_scale(&mut self, engine: &mut ChartEngine, shown: (f64, f64)) {
        let to = range(engine);
        self.anim.scale = (self.motion.price_scale && auto(engine) && shown != to).then_some(to);
        if self.anim.scale.is_some() {
            set_range(engine, shown);
        }
    }

    /// The view was set from outside: nothing goes on to where it was heading.
    pub fn stop(&mut self) {
        (self.anim.zoom, self.anim.scale, self.anim.fling) = (None, None, 0.0);
    }

    /// Turns a jump the app made on purpose, away from [`view_of`] before it, into a glide.
    pub fn glide_from(&mut self, engine: &mut ChartEngine, (was, scale): View) {
        self.stop();
        let to = time(engine);
        if self.motion.zoom && was != to {
            // From far away it starts two screens off: the way there would be a blur.
            let far = 2.0 * f64::from(self.last_plot_size.0) / to.0;
            self.anim.zoom = Some(to);
            set_time(engine, (was.0, was.1.clamp(to.1 - far, to.1 + far)));
        }
        self.ease_scale(engine, scale);
    }

    /// Scroll `pixels` with a glide, for the keyboard. `false` when momentum is off.
    pub fn fling(&mut self, pixels: f32) -> bool {
        if self.motion.momentum {
            // A key held down picks up speed, up to three steps' worth.
            let (step, now) = (pixels / FLING_MS, self.anim.fling);
            let going = if now * step > 0.0 { now } else { 0.0 };
            self.anim.fling = (going + step).clamp(-3.0 * step.abs(), 3.0 * step.abs());
        }
        self.motion.momentum
    }

    /// Takes a live bar for the last one on screen. `since_ms` is the time since the last one.
    pub fn glide_price(&mut self, engine: &mut ChartEngine, bar: Ohlcv, since_ms: u128) {
        let last = engine.visible_bars().last().copied();
        let ease = self.motion.price_changes && since_ms >= PRICE_GAP_MS;
        match last.filter(|l| ease && l.time_ms == bar.time_ms) {
            Some(last) => self.anim.price = Some((last, bar, 0.0, PRICE_MS)),
            None => {
                self.anim.price = None;
                engine.update_bar_series_only(bar);
            }
        }
    }

    /// The bars were replaced: a price on its way belongs to the old ones.
    pub fn drop_price(&mut self) {
        self.anim.price = None;
    }

    /// Lets the last bar on screen, just changed from `was`, get there in `ms`.
    pub fn glide_last(&mut self, engine: &mut ChartEngine, was: Ohlcv, ms: f32) {
        let Some(bar) = engine.visible_bars().last().copied().filter(|b| b.time_ms == was.time_ms && *b != was) else { return };
        engine.update_bar_series_only(was);
        self.anim.price = Some((was, bar, 0.0, ms));
    }

    /// Glides to where the bar opening at `time_ms` is the last one, `margin` bars from the edge.
    pub fn start_rewind(&mut self, engine: &ChartEngine, time_ms: i64, margin: f64) {
        self.stop();
        let bars = engine.display_bars_ref();
        let Some(index) = bars.partition_point(|b| b.time_ms <= time_ms).checked_sub(1) else { return };
        let to = index as f64 + margin - (bars.len() - 1) as f64;
        self.anim.rewind = Some(Rewind { index, from: engine.time_scale.right_offset, to, t: 0.0 });
    }

    /// The bars after the picked one are gone: nothing covers them any more. True when a rewind had
    /// got where it was going.
    pub fn end_rewind(&mut self) -> bool {
        self.invalidate_overlay();
        self.anim.rewind.take().is_some_and(|r| r.t >= 1.0)
    }

    pub fn rewound(&self) -> bool {
        self.anim.rewind.is_some_and(|r| r.t >= 1.0)
    }

    pub fn start_reveal(&mut self) {
        if self.motion.reveal {
            self.anim.reveal = Some(0.0);
        }
    }

    pub fn animating(&self) -> bool {
        self.anim.running()
    }

    /// One frame of whatever is under way, `ms` after the one before.
    pub fn tick(&mut self, engine: &mut ChartEngine, ms: f32) {
        let ms = ms.clamp(0.0, LONGEST_MS);
        let (width, height) = self.last_plot_size;
        let shown = range(engine);
        let mut moved = false;
        if let Some((from, to, t, most)) = self.anim.price {
            let t = t + ms;
            let k = f64::from(1.0 - (1.0 - (t / most).min(1.0)).powi(3));
            let at = |a: f64, b: f64| if t >= most { b } else { a + (b - a) * k };
            let bar = Ohlcv { high: at(from.high, to.high), low: at(from.low, to.low), close: at(from.close, to.close), ..to };
            engine.update_bar_series_only(bar);
            self.anim.price = (t < most).then_some((from, to, t, most));
            moved = true;
        }
        if self.anim.fling != 0.0 {
            let left = self.anim.fling * FLING_MS;
            let last = left.abs() < 1.0;
            let step = if last { left } else { left * share(ms, FLING_MS) as f32 };
            self.anim.fling = if last { 0.0 } else { self.anim.fling * (-ms / FLING_MS).exp() };
            engine.time_scale.pan_px(step);
            let wanted = engine.time_scale.right_offset;
            if width > 0.0 {
                engine.time_scale.clamp_offset(engine.display_bars_ref().len(), width);
            }
            // The end of the history stops it.
            if engine.time_scale.right_offset != wanted {
                self.anim.fling = 0.0;
            }
            moved = true;
        }
        if let Some(r) = self.anim.rewind.as_mut().filter(|r| r.t < 1.0) {
            r.t = (r.t + ms / REWIND_MS).min(1.0);
            engine.time_scale.right_offset = r.from + (r.to - r.from) * f64::from(r.progress());
            moved = true;
        }
        if let Some(to) = self.anim.zoom {
            let next = zoomed(time(engine), to, share(ms, ZOOM_MS));
            let there = (to.0 / next.0 - 1.0).abs() < 0.002 && ((to.1 - next.1) * to.0).abs() < 0.5;
            set_time(engine, if there { to } else { next });
            if there {
                self.anim.zoom = None;
            }
            moved = true;
        }
        if moved {
            engine.auto_fit_scales(width, height);
            // A live price alone moves the scale at once, as it does without its glide.
            if self.anim.scale.is_some() || self.motion.price_scale && self.anim.price.is_none() {
                self.ease_scale(engine, shown);
            }
        }
        if let Some(to) = self.anim.scale {
            let k = share(ms, SCALE_MS);
            let next = (shown.0 + (to.0 - shown.0) * k, shown.1 + (to.1 - shown.1) * k);
            let near = (to.0 - next.0).abs() + (to.1 - next.1).abs() < (to.1 - to.0).abs() * 0.002;
            set_range(engine, next);
            if near || !auto(engine) {
                self.anim.scale = None;
                // Bars that came meanwhile count too.
                engine.auto_fit_scales(width, height);
            }
        }
        if let Some(r) = self.anim.reveal {
            let r = r + ms / REVEAL_MS;
            self.anim.reveal = (r < 1.0).then_some(r);
        }
        self.invalidate_base();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::palette::ChartPalette;
    use zentra_core::SymbolInfo;

    fn engine() -> ChartEngine {
        let symbol = SymbolInfo { ticker: "X".into(), description: None, exchange: None, price_precision: 2, tick_size: 0.01 };
        let mut engine = ChartEngine::new(symbol, "60");
        engine.set_bars((0..100).map(|i| Ohlcv { time_ms: i * 3_600_000, open: 10.0, high: 11.0 + i as f64, low: 9.0, close: 10.0, volume: 1.0 }).collect());
        engine.auto_fit_scales(800.0, 400.0);
        engine
    }

    fn zoom() -> ChartInteraction {
        ChartInteraction::ZoomTime { factor: 2.0, anchor_x: 400.0, plot_width: 800.0 }
    }

    fn settle(view: &mut ChartViewState, engine: &mut ChartEngine) -> u32 {
        let mut frames = 0;
        while view.animating() {
            view.tick(engine, 8.0);
            frames += 1;
            assert!(frames < 200, "never stops");
        }
        frames
    }

    #[test]
    fn animations_are_off_by_default_glide_when_on_and_end_where_a_jump_would() {
        let (mut jumped, mut view) = (engine(), ChartViewState::new(ChartPalette::dark()));
        apply(&mut jumped, &mut view, zoom());
        assert!(!view.animating());

        let (mut glided, mut view) = (engine(), ChartViewState::new(ChartPalette::dark()));
        view.motion = Motion { zoom: true, momentum: true, price_scale: true, price_changes: true, reveal: true };
        let before = glided.time_scale.bar_spacing;
        apply(&mut glided, &mut view, zoom());
        assert_eq!(glided.time_scale.bar_spacing, before);
        assert!(settle(&mut view, &mut glided) > 1);
        assert_eq!(time(&glided), time(&jumped));
        assert_eq!(range(&glided), range(&jumped));

        let offset = glided.time_scale.right_offset;
        // A replay's start bar ends `margin` bars from the edge, and says so until taken away.
        view.start_rewind(&glided, 39 * 3_600_000, 10.0);
        settle(&mut view, &mut glided);
        assert_eq!(glided.time_scale.right_offset, 39.0 + 10.0 - 99.0);
        assert!(view.rewound() && view.end_rewind() && !view.rewound());
        glided.time_scale.right_offset = offset;

        assert!(view.fling(170.0));
        settle(&mut view, &mut glided);
        assert!(glided.time_scale.right_offset < offset);

        view.start_reveal();
        assert!(settle(&mut view, &mut glided) > 5);
    }

    #[test]
    fn a_zoom_holds_its_bar_and_takes_the_same_time_at_any_rate() {
        let at = |engine: &ChartEngine| engine.time_scale.bar_spacing * (engine.time_scale.right_offset + 40.0);
        let ends = [4.0, 16.0].map(|ms| {
            let (mut engine, mut view) = (engine(), ChartViewState::new(ChartPalette::dark()));
            view.motion.zoom = true;
            view.last_plot_size = (800.0, 400.0);
            // The bar 40 from the right.
            let anchor = 800.0 - at(&engine) as f32;
            apply(&mut engine, &mut view, ChartInteraction::ZoomTime { factor: 1.5, anchor_x: anchor, plot_width: 800.0 });
            let mut spent = 0.0;
            while view.animating() && spent < 64.0 {
                view.tick(&mut engine, ms);
                spent += ms;
                assert!((at(&engine) as f32 - (800.0 - anchor)).abs() < 1.0, "the bar moved to {}", at(&engine));
            }
            engine.time_scale.bar_spacing
        });
        assert!((ends[0] - ends[1]).abs() < 1e-6, "{ends:?}");
    }

    #[test]
    fn a_thrown_chart_runs_on_and_a_press_stops_it() {
        let (mut engine, mut view) = (engine(), ChartViewState::new(ChartPalette::dark()));
        view.motion.momentum = true;
        let pan = || ChartInteraction::PanPlot { delta_x: 12.0, delta_y: 0.0, plot_width: 800.0, plot_height: 400.0 };
        let throw = |engine: &mut ChartEngine, view: &mut ChartViewState, rest: u64| {
            apply(engine, view, ChartInteraction::Pressed { hide_crosshair: false });
            for _ in 0..6 {
                std::thread::sleep(std::time::Duration::from_millis(5));
                apply(engine, view, pan());
            }
            std::thread::sleep(std::time::Duration::from_millis(rest));
            apply(engine, view, ChartInteraction::Released);
        };
        throw(&mut engine, &mut view, 0);
        assert!(view.animating());
        let let_go = engine.time_scale.right_offset;
        view.tick(&mut engine, 8.0);
        assert!(engine.time_scale.right_offset < let_go);
        apply(&mut engine, &mut view, ChartInteraction::Pressed { hide_crosshair: false });
        assert!(!view.animating());
        // Held still before the button came up.
        throw(&mut engine, &mut view, 80);
        assert!(!view.animating());
    }

    #[test]
    fn a_live_price_glides_once_and_jumps_when_updates_come_back_to_back() {
        let (mut engine, mut view) = (engine(), ChartViewState::new(ChartPalette::dark()));
        view.motion.price_changes = true;
        let mut bar = *engine.visible_bars().last().unwrap();
        bar.close = 50.0;
        view.glide_price(&mut engine, bar, 5000);
        assert!(view.animating() && engine.visible_bars().last().unwrap().close == 10.0);
        settle(&mut view, &mut engine);
        assert_eq!(engine.visible_bars().last().unwrap().close, 50.0);
        bar.close = 60.0;
        view.glide_price(&mut engine, bar, 40);
        assert!(!view.animating() && engine.visible_bars().last().unwrap().close == 60.0);
    }
}
