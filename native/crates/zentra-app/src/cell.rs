//! One chart on screen: its engine, view, load state and drawing history.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};

use serde_json::{Map, Value, json};
use zentra_chart::{ChartPalette, ChartViewState, VOLUME, parse_hex_color};
use zentra_core::{
    ChartEngine, ChartType, InputValue, Ohlcv, PriceScaleMode, SymbolInfo, timeframe_to_ms,
};
use zentra_workspace::workspace::Chart;

use super::drawing_store::Market;
use super::script_app::{self, ScriptStudy};
use super::study_app::{self, Study};

/// Set when the reader has animations switched off in Windows.
pub static CALM: AtomicBool = AtomicBool::new(false);

/// Whether the chart's settings have an animation on. The ones that only follow the reader's own
/// hand start on; a live price that never rests would keep the screen busy.
pub fn animated(config: &Value, key: &str) -> bool {
    config[key].as_bool().unwrap_or(matches!(key, "animateZoom" | "panMomentum" | "animatePriceScale"))
}

/// Tab id and chart id.
pub type ChartKey = (String, String);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DataSource {
    #[default]
    Empty,
    Demo,
    Live,
    DisconnectedReal,
}

/// One undo step: drawings before and after, by id.
pub type Step = Vec<(String, Option<Value>, Option<Value>)>;

/// One entry of a chart's undo history.
pub enum Undo {
    Drawings(Step),
    /// Indicators that came and went, each with its place in the saved list.
    Indicators { added: Vec<(usize, Value)>, removed: Vec<(usize, Value)>, panes: [Vec<Value>; 2] },
}

/// The bars of a replay's update interval around its position.
#[derive(Default)]
pub struct Finer {
    pub bars: Vec<Ohlcv>,
    /// What they were made for: the interval and the market.
    pub of: String,
    /// The time they cover, bars or none: from here up to there.
    pub from: i64,
    pub to: i64,
    /// The fetch under way and the time it was asked for.
    pub due: Option<(u64, i64, i64)>,
}

/// A replay far behind the loaded bars: [`Cell::full`] holds a stretch of history around it.
pub struct Away {
    /// The bars loaded before, up to the present.
    pub home: Vec<Ohlcv>,
    /// Up to where the stretch is known.
    pub to: i64,
    /// How many times wider the next search is, after ones that found nothing.
    pub widen: i64,
}

impl Away {
    /// The last bar the market has.
    pub fn last(&self) -> Option<i64> {
        self.home.last().map(|b| b.time_ms)
    }
}

pub struct Cell {
    pub engine: ChartEngine,
    pub view_state: ChartViewState,
    pub data_source: DataSource,
    pub using_demo: bool,
    /// The market the workspace asked for and this chart has started to load.
    pub want: (String, String),
    pub pending_load: Option<(String, String)>,
    pub loading_older: bool,
    pub last_plot_width: f32,
    pub last_plot_height: f32,
    /// Bars changed since indicators and picture were last brought up to date.
    pub live_dirty: bool,
    /// When the last live price came.
    pub last_price_at: Option<std::time::Instant>,
    /// The whole series while a replay cuts what the engine sees.
    pub full: Option<Vec<Ohlcv>>,
    pub away: Option<Away>,
    /// The fetch of a stretch of history under way, and where that starts to be new.
    pub reach: Option<(u64, i64)>,
    pub unreachable: bool,
    pub finer: Finer,
    /// The replay jumped: its last bar goes to its place at the right edge.
    pub replay_moved: bool,
    /// The last bar of the replay as it stands, apart from its glide.
    pub shown: Option<Ohlcv>,
    /// What the engine was last cut to.
    pub cut: Option<(i64, usize, Option<Ohlcv>, Option<Ohlcv>)>,
    /// Lines for the bid and the ask, where the market's spread is known.
    pub bid_ask: bool,
    /// The saved fields last applied to the engine.
    pub look: Value,
    pub indicators: Option<Value>,
    /// Zentra's own indicators; the engine holds the built-in ones.
    pub studies: Vec<Study>,
    /// Script indicators; the engine draws their plots.
    pub script_studies: Vec<ScriptStudy>,
    pub loaded: Option<Market>,
    pub doc_version: u64,
    pub baseline: Value,
    pub seen_revision: u64,
    pub undo: Vec<Undo>,
    pub redo: Vec<Undo>,
    /// The next change belongs to the last step (the text of a new drawing).
    pub merge_step: bool,
    /// Not yet laid out: fit the bars once the canvas size is known.
    pub needs_fit: bool,
}

impl Cell {
    pub fn new(symbol: SymbolInfo, timeframe: &str) -> Self {
        let engine = ChartEngine::new(symbol, timeframe);
        let mut view_state = ChartViewState::new(ChartPalette::dark());
        view_state.volume = true;
        Cell {
            engine,
            view_state,
            data_source: DataSource::Empty,
            using_demo: false,
            want: (String::new(), String::new()),
            pending_load: None,
            loading_older: false,
            last_plot_width: 1100.0,
            last_plot_height: 620.0,
            live_dirty: false,
            last_price_at: None,
            full: None,
            away: None,
            reach: None,
            unreachable: false,
            finer: Finer::default(),
            replay_moved: false,
            shown: None,
            cut: None,
            bid_ask: false,
            look: Value::Null,
            indicators: None,
            studies: Vec::new(),
            script_studies: Vec::new(),
            loaded: None,
            doc_version: 0,
            baseline: Value::Null,
            seen_revision: 0,
            undo: Vec::new(),
            redo: Vec::new(),
            merge_step: false,
            needs_fit: true,
        }
    }

    pub fn set_data_source(&mut self, source: DataSource) {
        self.data_source = source;
        self.using_demo = source == DataSource::Demo;
    }

    /// The whole series, also what a replay hides.
    pub fn all_bars(&self) -> &[Ohlcv] {
        self.full.as_deref().unwrap_or_else(|| self.engine.series.bars())
    }

    /// The replay is over: the whole series again, from its newest bars.
    pub fn end_replay(&mut self) {
        (self.reach, self.unreachable, self.cut, self.shown) = (None, false, None, None);
        self.finer = Finer::default();
        let Some(full) = self.full.take() else { return };
        self.view_state.stop();
        self.view_state.drop_price();
        self.engine.set_bars(self.away.take().map_or(full, |a| a.home));
        self.engine.time_scale.right_offset = self.right_margin();
        self.view_state.crosshair.visible = false;
        self.view_state.ghost = None;
        self.refit();
    }

    /// Puts the bars loaded before back behind the stretch once that reaches them.
    pub fn join_home(&mut self) {
        self.cut = None;
        let reached = |a: &mut Away| a.home.first().is_some_and(|b| a.to >= b.time_ms);
        if let (Some(away), Some(full)) = (self.away.take_if(reached), &mut self.full) {
            let first = away.home[0].time_ms;
            full.retain(|b| b.time_ms < first);
            full.extend(away.home);
        }
    }

    /// The last moment of the bar on screen at `time`: the next one opens right after it.
    pub fn bar_end(&self, time: i64) -> i64 {
        let bars = self.all_bars();
        let next = bars.partition_point(|b| b.time_ms <= time);
        match (next.checked_sub(1), bars.get(next)) {
            (Some(_), Some(after)) => after.time_ms - 1,
            (Some(at), None) => (bars[at].time_ms + timeframe_to_ms(&self.engine.timeframe) - 1).max(time),
            (None, _) => time,
        }
    }

    /// The last bar the market has, past what a replay holds of it.
    pub fn newest(&self) -> Option<i64> {
        self.away.as_ref().and_then(Away::last).max(self.all_bars().last().map(|b| b.time_ms))
    }

    /// The newest bar that has happened, whatever its glide shows of it.
    pub fn settled(&self) -> Option<Ohlcv> {
        self.full.as_ref().and(self.shown).or_else(|| self.engine.series.bars().last().copied())
    }

    /// The bars at a replay's position. While it plays each update glides in, over `glide` ms.
    pub fn show_replayed(&mut self, bars: Vec<Ohlcv>, glide: Option<f32>) {
        let was = self.settled().filter(|_| self.full.is_some());
        let scrolled = self.engine.time_scale.right_offset;
        let jumped = std::mem::take(&mut self.replay_moved);
        let new = was.map_or(0, |w| bars.len() - bars.partition_point(|b| b.time_ms <= w.time_ms));
        self.shown = bars.last().copied();
        self.view_state.drop_price();
        self.engine.set_bars(bars);
        if jumped {
            self.view_state.stop();
            self.engine.time_scale.right_offset = self.right_margin();
            self.view_state.crosshair.visible = false;
            self.view_state.ghost = None;
        } else if scrolled < 0.0 {
            // A reader looking further back stays where they are.
            self.engine.time_scale.right_offset = scrolled - new as f64;
        }
        self.refit();
        if let (Some(was), Some(ms), false) = (was, glide, jumped) {
            self.view_state.glide_last(&mut self.engine, was, ms);
        }
    }

    pub fn refit(&mut self) {
        self.engine.auto_fit_scales(self.last_plot_width, self.last_plot_height);
        self.view_state.invalidate_base();
    }

    /// Shows the bars of a market. The first ones are fitted; after that the zoom is the reader's,
    /// and only the newest bars come back to the right edge.
    pub fn apply_bars_and_fit(&mut self, bars: Vec<Ohlcv>) {
        let first = self.all_bars().is_empty();
        // The first bars of a market are drawn in, where that is switched on.
        if first && !bars.is_empty() {
            self.view_state.start_reveal();
        }
        if self.full.is_some() {
            // The replay cuts the new series before anything is drawn.
            self.full = Some(bars);
            (self.away, self.reach, self.unreachable, self.cut, self.shown) = (None, None, false, None, None);
            self.engine.set_bars(Vec::new());
        } else {
            self.engine.set_bars(bars);
        }
        if first {
            self.fit();
        } else {
            self.view_state.stop();
            self.engine.time_scale.right_offset = self.right_margin();
            self.refit();
        }
    }

    /// The market on the chart was loaded anew: the reader keeps the place they look at.
    pub fn reload_bars(&mut self, mut bars: Vec<Ohlcv>) {
        let view = self.engine.time_scale.clone();
        // A lost connection takes no history away, unless too much was missed to join the two.
        if self.data_source == DataSource::DisconnectedReal && self.full.is_none() {
            let old = self.engine.series.bars();
            let first = bars.first().map_or(i64::MIN, |b| b.time_ms);
            if old.last().is_some_and(|b| b.time_ms >= first) {
                bars.splice(0..0, old.iter().take_while(|b| b.time_ms < first).copied().collect::<Vec<_>>());
            }
        }
        self.apply_bars_and_fit(bars);
        self.engine.time_scale = view;
        self.refit();
    }

    /// The bars kept free after the newest one.
    pub fn right_margin(&self) -> f64 {
        self.look[1]["rightOffset"].as_i64().map_or(10.0, |o| o.clamp(0, 500) as f64)
    }

    /// [`Self::fit`] at the reader's own wish: the chart glides there.
    pub fn reset_view(&mut self, from: zentra_chart::View) {
        self.fit();
        self.view_state.glide_from(&mut self.engine, from);
    }

    pub fn fit(&mut self) {
        self.view_state.stop();
        let width = self.last_plot_width;
        let bars = self.engine.display_bars_ref().len();
        if bars > 200 {
            // The newest 200 bars, with room after them.
            // Never under the least spacing the range is read with: a narrow chart would leave its left empty.
            self.engine.time_scale.bar_spacing = (f64::from(width) / (200.0 + self.right_margin())).max(zentra_core::TimeScale::MIN_SPACING);
            self.engine.time_scale.right_offset = self.right_margin();
        } else {
            self.engine.time_scale.fit_content(bars, width);
        }
        self.refit();
    }

    /// The saved look of a chart and of its tab.
    pub fn look_of(chart: &Chart, tab: &Map<String, Value>) -> Value {
        let pick = |k: &str| chart.rest.get(k).cloned().unwrap_or(Value::Null);
        json!([
            pick("priceStyle"), pick("rendererConfig"), pick("watermark"), pick("indicatorTitles"), pick("indicatorValues"),
            tab.get("theme"), tab.get("timezone"), pick("statuslineParts"),
        ])
    }

    pub fn apply_look(&mut self, look: Value) {
        if self.look == look {
            return;
        }
        let config = look[1].clone();
        let bool = |v: &Value, d: bool| v.as_bool().unwrap_or(d);
        let light = is_light(look[5].as_str());
        let theme = ChartPalette::of(look[5].as_str().unwrap_or("quiet-dark"));
        let mut palette = theme;
        paint_config(&mut palette, &config);
        self.view_state.palette = palette;
        self.view_state.ui = theme;
        // Windows' own switch for animations goes over the chart's.
        let on = |key: &str| animated(&config, key) && !CALM.load(Ordering::Relaxed);
        self.view_state.motion = zentra_chart::Motion {
            zoom: on("animateZoom"),
            momentum: on("panMomentum"),
            price_scale: on("animatePriceScale"),
            price_changes: on("animatePrice"),
            reveal: on("revealOnLoad"),
        };
        let margin = |key: &str| config[key].as_f64().map_or(super::prefs::DEFAULT_MARGIN as f64, |v| v.clamp(0.0, 45.0)) / 100.0;
        let scale = self.engine.price_scale_mut("main");
        (scale.margin_top, scale.margin_bottom) = (margin("marginTop"), margin("marginBottom"));
        self.view_state.watermark = bool(&look[2], false);
        self.bid_ask = bool(&config["bidAskLines"], false);
        let part = |key: &str| bool(&look[7][key], true);
        self.view_state.status = zentra_chart::StatusLine { market: part("market"), prices: part("ohlc"), change: part("change") };
        self.view_state.legend = (bool(&look[3], true), bool(&look[4], true));
        let o = &mut self.engine.options;
        o.theme = if light { "light" } else { "dark" }.to_string();
        o.timezone = look[6].as_str().unwrap_or("UTC").to_string();
        let defaults = zentra_core::ChartOptions::default();
        let grid = bool(&config["grid"], true);
        o.grid_vert = bool(&config["gridVertical"], grid);
        o.grid_horz = bool(&config["gridHorizontal"], grid);
        o.session_breaks = bool(&config["sessionBreaks"], defaults.session_breaks);
        o.show_last_price_line = bool(&config["showLastPriceLine"], defaults.show_last_price_line);
        o.axis_labels = bool(&config["axisLabels"], true);
        o.last_price_label = bool(&config["lastPriceLabel"], true);
        o.countdown = bool(&config["countdown"], true);
        o.price_scale_inverted = bool(&config["invertScale"], false);
        o.include_overlays_in_autoscale = bool(&config["includeOverlaysInAutoScale"], defaults.include_overlays_in_autoscale);
        o.price_scale_mode = match config["priceScale"].as_str() {
            Some("logarithmic") => PriceScaleMode::Logarithmic,
            Some("percentage") => PriceScaleMode::Percentage,
            Some("indexed") => PriceScaleMode::Indexed,
            _ => PriceScaleMode::Linear,
        };
        let offset = config["rightOffset"].as_i64();
        if offset != self.look[1]["rightOffset"].as_i64() {
            self.view_state.stop();
            let built_in = zentra_core::TimeScale::default().right_offset;
            self.engine.time_scale.right_offset = offset.map_or(built_in, |o| o.clamp(0, 500) as f64);
        }
        let kind = look[0].as_str().and_then(ChartType::from_id).unwrap_or(ChartType::Candlestick);
        let previous = self.engine.chart_type;
        self.engine.set_chart_type(kind);
        self.look = look;
        if previous != kind && (previous == ChartType::Renko || kind == ChartType::Renko) {
            self.fit();
        } else {
            self.refit();
        }
    }

    /// The indicators as the workspace document keeps them.
    pub fn indicator_list(&self) -> Value {
        let list = self.built_in().map(|i| {
            let inputs: Map<String, Value> = i.inputs.iter().map(|(k, v)| (k.clone(), input_to_value(v))).collect();
            let mut entry = json!({ "id": i.indicator_id, "visible": i.visible, "inputs": inputs });
            let overlay = self.engine.indicators.registry().get(&i.indicator_id).is_none_or(|d| d.overlay);
            if i.pane_id == "main" {
                if !overlay {
                    entry["pane"] = json!("main");
                }
            } else if let Some(owner) = self.owner(&i.pane_id) {
                let own = self.built_in().nth(owner).is_some_and(|o| o.instance_id == i.instance_id);
                if !(own && !overlay && i.pane_id == i.instance_id) {
                    entry["pane"] = json!(owner);
                }
            }
            (&i.instance_id, entry)
        });
        let studies = self.studies.iter().map(|s| (&s.instance, s.entry()));
        let scripts = self.script_studies.iter().map(|s| (&s.instance, s.entry()));
        let placed = list.chain(studies).chain(scripts).map(|(instance, mut entry)| {
            entry["z"] = json!(self.view_state.z_of(instance));
            entry
        });
        Value::Array(placed.collect())
    }

    /// Brings the engine to a saved indicator list. Instances that stay keep their id and pane.
    pub fn apply_indicators(&mut self, saved: Option<&Value>) {
        if saved == self.indicators.as_ref() {
            return;
        }
        self.indicators = saved.cloned();
        // A chart without a saved list has none.
        let list = match saved {
            Some(saved) => saved.as_array().map_or(&[][..], Vec::as_slice),
            None => &[],
        };
        if self.indicator_list().as_array().map(Vec::as_slice) == Some(list) {
            return;
        }
        study_app::apply(self, list);
        script_app::apply(self, list);
        let bars = self.engine.display_bars_ref().to_vec();
        let registry = self.engine.indicators.registry();
        let wanted: Vec<(String, bool, HashMap<String, InputValue>)> = list
            .iter()
            .filter_map(|v| {
                let id = v["id"].as_str()?;
                let mut inputs = registry.default_inputs(id)?;
                for (key, value) in &mut inputs {
                    if let Some(new) = value_to_input(&v["inputs"][key.as_str()], value) {
                        *value = new;
                    }
                }
                let id = registry.get(id)?.id;
                Some((id.to_string(), v["visible"].as_bool().unwrap_or(true), inputs))
            })
            .collect();
        let have: Vec<(String, String)> = self.built_in().map(|i| (i.instance_id.clone(), i.indicator_id.clone())).collect();
        if have.iter().map(|h| &h.1).eq(wanted.iter().map(|w| &w.0)) {
            for ((instance, _), (_, visible, inputs)) in have.iter().zip(wanted) {
                self.engine.indicators.update_inputs(instance, inputs, &bars);
                self.engine.indicators.set_visible(instance, visible);
            }
        } else {
            for (instance, _) in have {
                self.remove_indicator(&instance);
            }
            for (id, visible, inputs) in wanted {
                if let Some(instance) = self.add_indicator(&id, Some(inputs)) {
                    self.engine.indicators.set_visible(&instance, visible);
                }
            }
        }
        self.place(list);
        self.stack_as(list);
        self.refit();
    }

    /// Takes each indicator's place from its saved entry. One without a place goes behind
    /// everything before it, or in front where an older list said so.
    fn stack_as(&mut self, list: &[Value]) {
        let volume = self.view_state.z_of(VOLUME);
        self.view_state.z = [(VOLUME.to_string(), volume)].into();
        let mut built_in = self.built_in().map(|i| i.instance_id.clone()).collect::<Vec<_>>().into_iter();
        let mut studies = self.studies.iter().map(|s| s.instance.clone()).collect::<Vec<_>>().into_iter();
        for entry in list {
            let Some(id) = entry["id"].as_str() else { continue };
            let script = self.script_studies.iter().find(|s| s.id == id).map(|s| s.instance.clone());
            let instance = script.or_else(|| {
                if self.engine.indicators.registry().get(id).is_some() {
                    built_in.next()
                } else {
                    study_app::descriptor(id).and_then(|_| studies.next())
                }
            });
            let Some(instance) = instance else { continue };
            match entry["z"].as_f64() {
                Some(z) => _ = self.view_state.z.insert(instance, z),
                None => self.stack(&instance, entry["front"] == true || study_app::over_candles(id)),
            }
        }
    }

    /// A new indicator lies behind everything on the price, or in front of it all.
    pub fn stack(&mut self, instance: &str, top: bool) {
        self.view_state.z.entry(VOLUME.into()).or_insert(-1.0);
        let all = self.view_state.z.values().copied();
        let z = if top { all.fold(0.0, f64::max) + 1.0 } else { all.fold(0.0, f64::min) - 1.0 };
        self.view_state.z.insert(instance.into(), z);
    }

    /// What lies on the price pane from the back, the candles as None. No two share a place.
    fn layers(&self) -> Vec<(Option<String>, f64)> {
        let on_price = |instance: &str| self.engine.indicators.get(instance).is_none_or(|i| i.pane_id == "main");
        let volume = self.view_state.volume.then(|| VOLUME.to_string());
        let names = volume.into_iter().chain(self.shown_indicators().into_iter().map(|i| i.0).filter(|i| on_price(i)));
        let mut out: Vec<(Option<String>, f64)> = names.map(|i| (self.view_state.z_of(&i), Some(i))).map(|(z, i)| (i, z)).collect();
        out.push((None, 0.0));
        // The candles come before an indicator on their own place.
        out.sort_by(|a, b| a.1.total_cmp(&b.1).then(a.0.is_some().cmp(&b.0.is_some())));
        let mut i = 0;
        while i < out.len() {
            let run = out[i..].iter().take_while(|l| l.1 == out[i].1).count();
            let step = (out.get(i + run).map_or(out[i].1 + 1.0, |l| l.1) - out[i].1) / run as f64;
            for k in 1..run {
                out[i + k].1 += step * k as f64;
            }
            i += run;
        }
        out
    }

    /// What `instance` would pass by one step to the front or to the back: the candles (None) or
    /// an indicator. None where there is nothing.
    pub fn neighbour(&self, instance: &str, up: bool) -> Option<Option<String>> {
        let layers = self.layers();
        let at = layers.iter().position(|l| l.0.as_deref() == Some(instance))?;
        let next = if up { at + 1 } else { at.checked_sub(1)? };
        layers.get(next).map(|l| l.0.clone())
    }

    /// Moves `instance` one layer to the front or to the back.
    pub fn restack(&mut self, instance: &str, up: bool) {
        let layers = self.layers();
        let Some(at) = layers.iter().position(|l| l.0.as_deref() == Some(instance)) else { return };
        let z = |i: Option<usize>| i.and_then(|i| layers.get(i)).map(|l| l.1);
        let (near, far, out) = if up { (z(Some(at + 1)), z(Some(at + 2)), 1.0) } else { (z(at.checked_sub(1)), z(at.checked_sub(2)), -1.0) };
        let Some(near) = near else { return };
        let to = far.map_or(near + out, |far| (near + far) / 2.0);
        self.view_state.z.extend(layers.into_iter().filter_map(|(i, z)| Some((i?, z))));
        self.view_state.z.insert(instance.into(), to);
        self.view_state.invalidate_base();
    }

    /// Puts each built-in indicator in the pane its saved entry names. `"pane"` is absent for
    /// the usual place (the price pane, or one of its own), `"main"`, or the place in the list
    /// of the indicator whose pane it shares (its own place: a new pane of its own).
    fn place(&mut self, list: &[Value]) {
        let registry = self.engine.indicators.registry();
        let entries: Vec<&Value> = list.iter().filter(|v| v["id"].as_str().is_some_and(|id| registry.get(id).is_some())).collect();
        let have: Vec<(String, bool)> = self.built_in().map(|i| (i.instance_id.clone(), registry.get(&i.indicator_id).is_none_or(|d| d.overlay))).collect();
        let usual = |n: usize| if have[n].1 { "main".to_string() } else { have[n].0.clone() };
        let wanted = |n: usize| match &entries[n]["pane"] {
            Value::String(_) => "main".to_string(),
            v => match v.as_u64().map(|o| o as usize).filter(|&o| o < have.len() && o < entries.len()) {
                None => usual(n),
                // The pane of an indicator that is in its usual one.
                Some(o) if entries[o]["pane"].is_null() && !have[o].1 => have[o].0.clone(),
                Some(o) => format!("{}@", have[o].0),
            },
        };
        let panes: Vec<(String, String)> = (0..have.len().min(entries.len())).map(|n| (have[n].0.clone(), wanted(n))).collect();
        self.set_panes(panes);
    }

    /// Moves instances between panes, adding the panes they need and taking away the empty ones.
    fn set_panes(&mut self, moves: Vec<(String, String)>) {
        let mut left = Vec::new();
        for (instance, pane) in moves {
            let Some(old) = self.engine.indicators.get(&instance).map(|i| i.pane_id.clone()) else { continue };
            if old == pane {
                continue;
            }
            if pane != "main" && !self.engine.panes.has_pane(&pane) {
                self.engine.panes.add_pane(&pane, 0.333);
            }
            self.engine.indicators.set_pane(&instance, &pane);
            left.push(old);
        }
        for pane in left {
            if pane != "main" && !self.engine.indicators.list().iter().any(|i| i.pane_id == pane) {
                self.engine.remove_indicator_pane(&pane);
            }
        }
    }

    /// The built-in indicator a pane is named after: the one that made it, else the first in it.
    fn owner(&self, pane: &str) -> Option<usize> {
        self.built_in().position(|i| i.pane_id == pane && i.instance_id == pane).or_else(|| self.built_in().position(|i| i.pane_id == pane))
    }

    /// Where the menu can send an indicator: none for what only draws shapes over the price. A
    /// script has a panel of its own or none.
    pub fn move_targets(&self, instance: &str) -> Vec<(Place, Option<String>)> {
        if self.script_studies.iter().any(|s| s.instance == instance) {
            let over = self.engine.indicators.get(instance).is_none_or(|i| i.pane_id == "main");
            return vec![(if over { Place::New } else { Place::Main }, None)];
        }
        let Some(own) = self.built_in().find(|i| i.instance_id == instance).map(|i| i.pane_id.clone()) else { return Vec::new() };
        let mut out: Vec<(Place, Option<String>)> = Vec::new();
        for i in self.built_in() {
            let pane = &i.pane_id;
            if *pane == "main" || *pane == own || out.iter().any(|t| t.0 == Place::Pane(pane.clone())) {
                continue;
            }
            let named = self.owner(pane).and_then(|n| self.built_in().nth(n));
            let name = named.and_then(|n| self.engine.indicators.registry().get(&n.indicator_id)).map(|d| study_app::core_name(d.id, d.name).to_string());
            out.push((Place::Pane(pane.clone()), name));
        }
        if own != "main" {
            out.push((Place::Main, None));
        }
        if own == "main" || self.engine.indicators.list().iter().filter(|i| i.pane_id == own).count() > 1 {
            out.push((Place::New, None));
        }
        out
    }

    pub fn move_indicator(&mut self, instance: &str, to: Place) {
        if let Some(i) = self.script_studies.iter().position(|s| s.instance == instance) {
            script_app::move_script(self, i, to == Place::Main);
            return;
        }
        let pane = match to {
            Place::Main => "main".to_string(),
            Place::Pane(pane) => pane,
            Place::New => (0..).map(|n| format!("{instance}@{n}")).find(|p| !self.engine.panes.has_pane(p)).unwrap_or_default(),
        };
        self.set_panes(vec![(instance.to_string(), pane)]);
    }

    pub fn add_indicator(&mut self, id: &str, inputs: Option<HashMap<String, InputValue>>) -> Option<String> {
        let overlay = self.engine.indicators.registry().get(id).is_none_or(|d| d.overlay);
        let bars = if self.engine.chart_type == ChartType::Renko {
            self.engine.display_bars_ref().to_vec()
        } else {
            self.engine.visible_bars().to_vec()
        };
        let instance = self.engine.indicators.add(id, None, inputs, &bars)?;
        if !overlay {
            self.engine.panes.add_pane(&instance, 0.333);
        }
        self.stack(&instance, false);
        Some(instance)
    }

    /// The registry's indicators; scripts are kept apart.
    pub fn built_in(&self) -> impl Iterator<Item = &zentra_core::ActiveIndicator> {
        self.engine.indicators.list().iter().filter(|i| i.title.is_none())
    }

    /// Every indicator of the chart: instance, name, whether it shows.
    pub fn shown_indicators(&self) -> Vec<(String, String, bool)> {
        let core = self.built_in().map(|i| {
            let name = self.engine.indicators.registry().get(&i.indicator_id).map_or(i.indicator_id.as_str(), |d| d.short_name);
            (i.instance_id.clone(), name.to_string(), i.visible)
        });
        let own = self.studies.iter().map(|s| (s.instance.clone(), study_app::title(s.type_id).to_string(), s.visible));
        let scripts = self.script_studies.iter().map(|s| (s.instance.clone(), s.label(), s.visible));
        core.chain(own).chain(scripts).collect()
    }

    pub fn toggle_indicator(&mut self, instance: &str) {
        if let Some(s) = self.studies.iter_mut().find(|s| s.instance == instance) {
            s.visible = !s.visible;
        } else if let Some(s) = self.script_studies.iter_mut().find(|s| s.instance == instance) {
            s.visible = !s.visible;
            // Shown again, it runs on the bars of now.
            s.restart();
            self.engine.indicators.set_visible(instance, s.visible);
        } else if let Some(visible) = self.engine.indicators.get(instance).map(|i| i.visible) {
            self.engine.indicators.set_visible(instance, !visible);
        }
    }

    pub fn remove_indicator(&mut self, instance: &str) {
        self.studies.retain(|s| s.instance != instance);
        self.script_studies.retain(|s| s.instance != instance);
        self.view_state.z.remove(instance);
        script_app::shapes(self);
        let pane = self.engine.indicators.get(instance).map(|i| i.pane_id.clone());
        self.engine.indicators.remove(instance);
        if let Some(pane) = pane
            && pane != "main"
            && !self.engine.indicators.list().iter().any(|i| i.pane_id == pane)
        {
            self.engine.remove_indicator_pane(&pane);
        }
    }
}

/// Where the "Move to panel" menu sends an indicator.
#[derive(Debug, Clone, PartialEq)]
pub enum Place {
    Main,
    Pane(String),
    New,
}

pub fn is_light(theme: Option<&str>) -> bool {
    theme.is_some_and(|t| zentra_chart::split(t).1)
}

pub fn input_to_value(v: &InputValue) -> Value {
    match v {
        InputValue::Int(v) => json!(v),
        InputValue::Float(v) => json!(v),
        InputValue::Bool(v) => json!(v),
        InputValue::Str(v) | InputValue::Color(v) => json!(v),
    }
}

/// `v` as an input of the same kind as `like`.
pub fn value_to_input(v: &Value, like: &InputValue) -> Option<InputValue> {
    match like {
        InputValue::Int(_) => v.as_i64().or_else(|| v.as_f64().map(|f| f.round() as i64)).map(InputValue::Int),
        InputValue::Float(_) => v.as_f64().map(InputValue::Float),
        InputValue::Bool(_) => v.as_bool().map(InputValue::Bool),
        InputValue::Str(_) => v.as_str().map(|s| InputValue::Str(s.into())),
        InputValue::Color(_) => v.as_str().map(|s| InputValue::Color(s.into())),
    }
}

/// The bars a replay shows: every update before `end` has happened, nothing after it. A bar
/// still forming at `end` is built from the finer bars of the same market, or shows its open.
pub fn cut_bars(full: &[Ohlcv], timeframe: &str, end: i64, finer: &[Ohlcv]) -> Vec<Ohlcv> {
    let span = timeframe_to_ms(timeframe);
    let mut n = 0;
    while n < full.len() && (full[n].time_ms + span <= end || full.get(n + 1).is_some_and(|b| b.time_ms <= end)) {
        n += 1;
    }
    let mut out = full[..n].to_vec();
    if let Some(forming) = full.get(n).filter(|b| b.time_ms < end) {
        let from = finer.partition_point(|b| b.time_ms < forming.time_ms);
        let to = finer.partition_point(|b| b.time_ms < end);
        let mut bar = Ohlcv { high: forming.open, low: forming.open, close: forming.open, volume: 0.0, ..*forming };
        for f in &finer[from..to.max(from)] {
            bar.high = bar.high.max(f.high);
            bar.low = bar.low.min(f.low);
            bar.close = f.close;
            bar.volume += f.volume;
        }
        out.push(bar);
    }
    out
}

/// What changed between two drawing documents.
pub fn diff(before: &Value, after: &Value) -> Step {
    let list = |v: &Value| -> Vec<(String, Value)> {
        v["drawings"].as_array().into_iter().flatten().filter_map(|d| Some((d["id"].as_str()?.to_string(), d.clone()))).collect()
    };
    let (a, b) = (list(before), list(after));
    let find = |l: &[(String, Value)], id: &str| l.iter().find(|e| e.0 == id).map(|e| e.1.clone());
    let mut out: Step = a
        .iter()
        .filter_map(|(id, old)| {
            let new = find(&b, id);
            (new.as_ref() != Some(old)).then(|| (id.clone(), Some(old.clone()), new))
        })
        .collect();
    out.extend(b.iter().filter(|(id, _)| find(&a, id).is_none()).map(|(id, new)| (id.clone(), None, Some(new.clone()))));
    out
}

/// Takes `step` back (or does it again) on `document`. Other charts' drawings stay.
pub fn apply_step(document: &mut Value, step: &Step, back: bool) {
    let Some(list) = document["drawings"].as_array_mut() else { return };
    for (id, before, after) in step {
        let target = if back { before } else { after };
        let at = list.iter().position(|d| d["id"].as_str() == Some(id));
        match (at, target) {
            (Some(i), Some(v)) => list[i] = v.clone(),
            (Some(i), None) => {
                list.remove(i);
            }
            (None, Some(v)) => list.push(v.clone()),
            (None, None) => {}
        }
    }
}

/// The colours and line looks the saved chart settings put over the theme's.
pub fn paint_config(p: &mut ChartPalette, config: &Value) {
    let colour = |v: &Value, d| v.as_str().map_or(d, |c| parse_hex_color(c, d));
    let c = &config["candles"];
    p.bull = colour(&c["up"], p.bull);
    p.bear = colour(&c["down"], p.bear);
    let on = |key: &str, d: bool| c[key].as_bool().unwrap_or(d);
    let off = iced::Color::TRANSPARENT;
    let body = on("body", true);
    p.body_up = if body { p.bull } else { off };
    p.body_down = if body { p.bear } else { off };
    let wick = on("wick", true);
    p.wick_up = if wick { colour(&c["wickUp"], p.bull) } else { off };
    p.wick_down = if wick { colour(&c["wickDown"], p.bear) } else { off };
    let edge = on("borders", false);
    p.edge_up = if edge { colour(&c["borderUp"], p.bull) } else { off };
    p.edge_down = if edge { colour(&c["borderDown"], p.bear) } else { off };
    let own = |key: &str| config[key].as_str().map(|c| parse_hex_color(c, iced::Color::TRANSPARENT)).filter(|c| c.a > 0.0);
    *p = p.on_background(own("background"), own("textColor"));
    p.border = colour(&config["scaleBorderColor"], p.border);
    p.separator = colour(&config["separatorColor"], p.border);
    let number = |key: &str, default: f64, min: f64, max: f64| config[key].as_f64().map_or(default, |v| v.clamp(min, max)) as f32;
    let volume = &config["volume"];
    // What Reset stored before each style had a volume of its own.
    let old = volume["upColor"] == "#089981" && volume["downColor"] == "#f23645" && volume["height"] == 20;
    let hidden = volume["hidden"] == true;
    let volume = if old { &Value::Null } else { volume };
    for (ink, key) in [(&mut p.volume_up, "upColor"), (&mut p.volume_down, "downColor")] {
        // Half as strong as chosen, for the candles in front of the bars.
        *ink = colour(&volume[key], iced::Color { a: ink.a * 2.0, ..*ink });
        ink.a *= 0.5;
    }
    let height = volume["height"].as_f64().map_or(f64::from(p.volume_height) * 100.0, |v| v.clamp(5.0, 100.0));
    p.volume_height = if hidden { 0.0 } else { height as f32 / 100.0 };
    p.text_size = number("textSize", 11.0, 8.0, 24.0);
    p.indicator_scale = number("indicatorTextSize", 75.0, 50.0, 200.0) / 75.0;
    p.candle_spacing = number("candleSpacing", 1.0, 0.0, 10.0);
    p.grid = colour(&config["gridColor"], p.grid);
    p.crosshair = colour(&config["crosshairColor"], p.crosshair);
    p.crosshair_width = config["crosshairWidth"].as_f64().map_or(1.0, |w| w.clamp(1.0, 4.0) as f32);
    p.crosshair_style = match config["crosshairStyle"].as_str() {
        Some("solid") => 0,
        Some("dotted") => 2,
        _ => 1,
    };
}
