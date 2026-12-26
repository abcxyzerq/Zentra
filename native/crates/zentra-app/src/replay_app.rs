//! Replay of one tab: the charts' engines only ever hold what had happened at the cursor.

use std::time::Duration;

use zentra_core::{Ohlcv, timeframe_to_ms};
use zentra_indicators::Request;
use zentra_workspace::replay::{GoTo, Replay, Seek, timeframe_ms};
use zentra_workspace::time::{from_local_input, to_local_input};

use super::cell::{Away, CALM, DataSource, Finer, cut_bars};
use super::i18n::msg;
use super::{App, Cell, ChartKey, RightPanel};
use crate::feed::FeedCommand;

#[derive(Debug, Clone, Copy)]
pub enum ReplayCommand {
    Toggle,
    SelectBar,
    Play,
    Step,
    /// Not on the bar, as today.
    #[allow(dead_code)]
    StepBack,
    Faster,
    Slower,
}

#[derive(Debug, Clone)]
pub enum ReplayMsg {
    Command(ReplayCommand),
    Speed(usize),
    /// The update interval: finer bars build the chart's forming bar.
    Interval(&'static str),
    GoTo(GoTo),
    /// Asks for a date and time.
    GoToAsk,
    GoToInput(String),
    GoToSubmit,
    GoToClose,
    Leave,
    Tick,
    /// The scrubber is being dragged to this time.
    Scrub(i64),
    ScrubDone,
}

/// What the `instance` of every fetch for a replay starts with.
pub const FETCH: &str = "replay-";
/// Bars of the update interval from the replay's position on.
const FINER: &str = "replay-finer";
/// A stretch of history around a moment far from the loaded bars, and the one after it.
const WINDOW: &str = "replay-window";
const AHEAD: &str = "replay-ahead";
const OLDER: &str = "replay-older";
/// The bars one fetch brings: finer ones, and those of a chart.
const FINER_PAGE: usize = 5000;
const AHEAD_PAGE: usize = 1000;
/// With fewer hidden bars than this the next stretch is fetched.
const AHEAD_LOW: usize = 200;
/// The longest an update glides, as a live price does.
const GLIDE_MS: f32 = 90.0;

/// How long a stretch of `page` bars may last, a closed market in it included.
fn reach_ms(page: usize, step: i64) -> i64 {
    const LONGEST_CLOSED: i64 = 10 * 86_400_000;
    step.saturating_mul(page as i64 * 3 / 2).max(LONGEST_CLOSED)
}

/// Up to where an answer knows the market: a full page may have been cut short.
fn known_to(bars: &[Ohlcv], page: usize, asked: i64, step: i64) -> i64 {
    bars.last().filter(|_| bars.len() >= page).map_or(asked, |b| b.time_ms + step)
}

/// Demo bars have no finer history: each is walked from its open through both ends to its close.
fn split(bars: &[Ohlcv], span: i64, step: i64) -> Vec<Ohlcv> {
    let n = (span / step.max(1)).clamp(1, 60);
    let mut out = Vec::with_capacity(bars.len() * n as usize);
    for b in bars {
        let (first, second) = if b.close >= b.open { (b.low, b.high) } else { (b.high, b.low) };
        let path = [b.open, first, second, b.close];
        let at = |i: i64| {
            let t = i as f64 / n as f64 * 3.0;
            let leg = (t.floor() as usize).min(2);
            path[leg] + (path[leg + 1] - path[leg]) * (t - leg as f64)
        };
        // The extremes belong to the pieces that pass the corners.
        for i in 0..n {
            let (open, close) = (at(i), at(i + 1));
            let (mut high, mut low) = (open.max(close), open.min(close));
            for corner in 1..3i64 {
                let c = corner * n;
                if i * 3 < c && c <= (i + 1) * 3 {
                    high = high.max(path[corner as usize]);
                    low = low.min(path[corner as usize]);
                }
            }
            out.push(Ohlcv { time_ms: b.time_ms + i * step, open, high, low, close, volume: b.volume / n as f64 });
        }
    }
    out
}

/// The update times one step can reveal: every bar open of the tab's charts.
fn times_of<'a>(bars: impl Iterator<Item = &'a [Ohlcv]>) -> Vec<i64> {
    let mut out: Vec<i64> = bars.flat_map(|b| b.iter().map(|b| b.time_ms)).collect();
    out.sort_unstable();
    out.dedup();
    out
}

impl App {
    pub fn replay(&self) -> Option<&Replay> {
        self.doc.tab(&self.active.0)?.replay.as_ref()
    }

    pub fn replay_times(&self, tab: &str) -> Vec<i64> {
        times_of(self.cells.iter().filter(|(k, _)| k.0 == tab).flat_map(|(_, c)| [c.all_bars(), c.finer.bars.as_slice()]))
    }

    fn cells_of(&self, tab: &str) -> Vec<ChartKey> {
        self.cells.keys().filter(|k| k.0 == tab).cloned().collect()
    }

    fn until(&self, tab: &str) -> Option<i64> {
        self.doc.tab(tab)?.replay.as_ref()?.until()
    }

    fn fetch_replay(&mut self, key: &ChartKey, instance: &str, requests: Vec<Request>) -> u64 {
        self.replay_fetch += 1;
        self.send(FeedCommand::Fetch { key: key.clone(), instance: instance.into(), id: self.replay_fetch, requests });
        self.replay_fetch
    }

    /// Whether the terminal can be asked for more bars of this chart.
    fn can_reach(&self, key: &ChartKey) -> bool {
        self.feed_connected && self.cells.get(key).is_some_and(|c| c.data_source == DataSource::Live)
    }

    /// Keeps the finer bars the tab's interval asks for loaded around its position; demo charts
    /// make theirs.
    fn load_finer(&mut self, tab: &str, interval: &str, until: i64) {
        let step = timeframe_ms(interval);
        for key in self.cells_of(tab) {
            let reachable = self.can_reach(&key);
            let Some(cell) = self.cells.get_mut(&key) else { continue };
            let span = timeframe_to_ms(&cell.engine.timeframe);
            let splits = interval != "auto" && step < span;
            let of = if splits { format!("{interval} {} {}", cell.engine.symbol.ticker, cell.engine.timeframe) } else { String::new() };
            if cell.finer.of != of {
                cell.finer = Finer { of, ..Finer::default() };
                cell.cut = None;
            }
            if !splits {
                continue;
            }
            if cell.using_demo {
                if cell.finer.bars.is_empty() {
                    cell.finer = Finer { bars: split(cell.all_bars(), span, step), of: std::mem::take(&mut cell.finer.of), from: i64::MIN, to: i64::MAX, due: None };
                }
                continue;
            }
            // From the open of the bar in progress.
            let bars = cell.all_bars();
            let next = bars.partition_point(|b| b.time_ms <= until + 1);
            let need = next.checked_sub(1).map(|i| bars[i].time_ms).filter(|open| until + 1 < open + span).unwrap_or(until + 1);
            let finer = &cell.finer;
            let held = finer.from <= need && need <= finer.to && finer.to > 0;
            let enough = held && finer.to - until > (finer.to - finer.from) / 4;
            if enough || finer.due.is_some() || !reachable {
                continue;
            }
            let from = if held { finer.to } else { need };
            let to = from + reach_ms(FINER_PAGE, step);
            let request = Request { symbol: cell.engine.symbol.ticker.clone(), timeframe: interval.into(), limit: FINER_PAGE, from: Some(from), to: Some(to) };
            let id = self.fetch_replay(&key, FINER, vec![request]);
            if let Some(cell) = self.cells.get_mut(&key) {
                cell.finer.due = Some((id, from, to));
            }
        }
    }

    /// Asks for the bars around `time`: as many as a chart opens with before it, a stretch after.
    fn load_window(&mut self, key: &ChartKey, time: i64) {
        let before = self.bars_to_fetch();
        let Some(cell) = self.cells.get(key) else { return };
        let ask = |limit, from, to| Request { symbol: cell.engine.symbol.ticker.clone(), timeframe: cell.engine.timeframe.clone(), limit, from, to: Some(to) };
        let ahead = time + 1 + reach_ms(AHEAD_PAGE, timeframe_to_ms(&cell.engine.timeframe));
        let requests = vec![ask(before, None, time), ask(AHEAD_PAGE, Some(time + 1), ahead)];
        let id = self.fetch_replay(key, WINDOW, requests);
        if let Some(cell) = self.cells.get_mut(key) {
            cell.reach = Some((id, time));
        }
    }

    /// Asks for the next stretch of hidden bars once few are left.
    fn load_ahead(&mut self, key: &ChartKey, until: i64) {
        let Some(cell) = self.cells.get(key).filter(|c| c.reach.is_none()) else { return };
        let Some(away) = &cell.away else { return };
        let bars = cell.all_bars();
        if bars.len() - bars.partition_point(|b| b.time_ms <= until) >= AHEAD_LOW {
            return;
        }
        // Over a closed market, or bars the terminal still downloads, the search widens.
        let wide = reach_ms(AHEAD_PAGE, timeframe_to_ms(&cell.engine.timeframe)).saturating_mul(away.widen);
        let from = away.to;
        let request = Request {
            symbol: cell.engine.symbol.ticker.clone(),
            timeframe: cell.engine.timeframe.clone(),
            limit: AHEAD_PAGE,
            from: Some(from),
            to: Some(from.saturating_add(wide)),
        };
        let id = self.fetch_replay(key, AHEAD, vec![request]);
        if let Some(cell) = self.cells.get_mut(key) {
            cell.reach = Some((id, from.saturating_add(wide)));
        }
    }

    /// Bars older than what a replaying chart holds.
    pub(super) fn replay_older(&mut self, key: &ChartKey, oldest: i64) {
        let Some(cell) = self.cells.get(key) else { return };
        let request = Request { symbol: cell.engine.symbol.ticker.clone(), timeframe: cell.engine.timeframe.clone(), limit: 1001, from: None, to: Some(oldest - 1) };
        self.fetch_replay(key, OLDER, vec![request]);
    }

    /// An answer to one of the fetches above.
    pub(super) fn replay_bars(&mut self, key: &ChartKey, instance: &str, id: u64, mut bars: Vec<Vec<Ohlcv>>) {
        let Some(cell) = self.cells.get_mut(key) else { return };
        let step = timeframe_to_ms(&cell.engine.timeframe);
        let last = bars.pop().unwrap_or_default();
        match instance {
            FINER => {
                let Some((_, from, to)) = cell.finer.due.filter(|d| d.0 == id) else { return };
                let own = cell.finer.of.split(' ').next().map_or(60_000, timeframe_ms);
                let finer = &mut cell.finer;
                finer.due = None;
                if from != finer.to {
                    finer.bars.clear();
                    finer.from = from;
                }
                let end = finer.bars.last().map_or(i64::MIN, |b| b.time_ms);
                finer.to = known_to(&last, FINER_PAGE, to, own);
                finer.bars.extend(last.into_iter().filter(|b| b.time_ms > end && b.time_ms >= from));
                cell.cut = None;
            }
            OLDER => {
                cell.loading_older = false;
                let Some(full) = &mut cell.full else { return };
                let first = full.first().map_or(i64::MAX, |b| b.time_ms);
                full.splice(0..0, last.into_iter().filter(|b| b.time_ms < first));
                cell.cut = None;
            }
            WINDOW => {
                let Some((_, time)) = cell.reach.filter(|r| r.0 == id) else { return };
                cell.reach = None;
                let mut stretch = bars.pop().unwrap_or_default();
                stretch.retain(|b| b.time_ms <= time);
                let jump = self.replay_jump.take_if(|j| j.0 == *key);
                if stretch.is_empty() {
                    cell.unreachable = true;
                    if jump.is_some() {
                        self.notice = Some(msg("replay.failed", "Could not start the replay there.").into());
                    }
                    return;
                }
                let to = known_to(&last, AHEAD_PAGE, time + 1 + reach_ms(AHEAD_PAGE, step), step);
                stretch.extend(last.into_iter().filter(|b| b.time_ms > time));
                let home = cell.away.take().map_or_else(|| cell.all_bars().to_vec(), |a| a.home);
                cell.away = Some(Away { home, to, widen: 1 });
                cell.full = Some(stretch);
                cell.join_home();
                if let Some((key, from, restart)) = jump {
                    self.jump(&key, from, restart);
                }
            }
            AHEAD => {
                let Some((_, to)) = cell.reach.filter(|r| r.0 == id) else { return };
                cell.reach = None;
                let (Some(away), Some(full)) = (&mut cell.away, &mut cell.full) else { return };
                if last.is_empty() {
                    away.widen = away.widen.saturating_mul(4);
                    // Nothing up to the bars held before: they come next.
                    if away.home.first().is_some_and(|b| to >= b.time_ms) {
                        away.to = to;
                    }
                } else {
                    let end = full.last().map_or(i64::MIN, |b| b.time_ms);
                    away.to = known_to(&last, AHEAD_PAGE, to, step);
                    away.widen = 1;
                    full.extend(last.into_iter().filter(|b| b.time_ms > end));
                }
                cell.join_home();
            }
            _ => {}
        }
        if std::mem::take(&mut self.replay_owed) {
            self.update_replay(ReplayMsg::Command(ReplayCommand::Step));
        }
    }

    /// Whether the next update waits for bars on their way.
    fn held(&self, tab: &str) -> bool {
        let Some(until) = self.until(tab) else { return false };
        self.cells.iter().filter(|(k, _)| k.0 == tab).any(|(_, c)| {
            let known = c.finer.from <= until + 1 && until + 1 < c.finer.to;
            (c.finer.due.is_some() && !known) || (c.away.is_some() && c.all_bars().last().is_none_or(|b| b.time_ms <= until))
        })
    }

    /// The last bar of the market was shown: the replay ends, its bar stays.
    fn end_if_done(&mut self, tab: &str) {
        let more = self.cells.iter().any(|(k, c)| k.0 == tab && c.away.is_some());
        let times = self.replay_times(tab);
        if let Some(r) = self.doc.tab_mut(tab).and_then(|t| t.replay.as_mut())
            && r.cursor().is_some()
            && r.remaining(&times) == 0
            && !more
        {
            r.finish();
        }
    }

    /// The timer a playing replay on screen needs; never faster than 30 a second.
    pub(super) fn replay_interval(&self) -> Option<Duration> {
        self.doc
            .windows
            .iter()
            .filter(|w| self.windows.get(&w.id).is_none_or(|id| !self.minimized.contains(id)))
            .filter_map(|w| w.active_tab().replay.as_ref())
            .filter(|r| r.playing())
            .map(|r| r.speed().1)
            .min()
            .map(|ms| Duration::from_millis(ms.max(34) as u64))
    }

    /// Cuts every chart to its tab's replay position, or gives the whole series back.
    pub(super) fn apply_replay(&mut self) {
        let tabs: Vec<(String, Option<Replay>)> =
            self.doc.windows.iter().flat_map(|w| w.tabs.iter()).map(|t| (t.id.clone(), t.replay.clone())).collect();
        for (tab, replay) in tabs {
            let keys = self.cells_of(&tab);
            let picking = replay.as_ref().is_some_and(|r| r.picking);
            for key in &keys {
                if let Some(cell) = self.cells.get_mut(key) {
                    cell.view_state.picking = picking;
                }
            }
            let Some((replay, until)) = replay.and_then(|r| r.until().map(|u| (r, u))) else {
                for key in &keys {
                    if let Some(cell) = self.cells.get_mut(key).filter(|c| c.full.is_some() || c.finer.to != 0) {
                        cell.end_replay();
                    }
                }
                continue;
            };
            // Charts side by side share one clock, which moves by the interval.
            let stride = if keys.len() > 1 && replay.interval != "auto" { timeframe_ms(replay.interval) } else { 0 };
            if replay.stride != stride
                && let Some(r) = self.doc.tab_mut(&tab).and_then(|t| t.replay.as_mut())
            {
                r.stride = stride;
            }
            for key in &keys {
                if !self.can_reach(key) {
                    continue;
                }
                let Some(cell) = self.cells.get(key) else { continue };
                // Another timeframe may not reach back to where the replay stands.
                if cell.reach.is_none() && !cell.unreachable && cell.all_bars().first().is_some_and(|b| b.time_ms > until) {
                    self.load_window(key, until);
                } else {
                    self.load_ahead(key, until);
                }
            }
            self.load_finer(&tab, replay.interval, until);
            let end = until.saturating_add(1);
            let glide = (GLIDE_MS).min(replay.speed().1 as f32 / 4.0);
            let glide = Some(glide).filter(|ms| replay.playing() && *ms >= 16.0 && !CALM.load(std::sync::atomic::Ordering::Relaxed));
            for key in &keys {
                // Finer bars of the same market form the bar in progress.
                let me = &self.cells[key];
                let span = timeframe_to_ms(&me.engine.timeframe);
                let bars = me.all_bars();
                let forming = bars.partition_point(|b| b.time_ms < end).checked_sub(1).map_or(end, |i| bars[i].time_ms);
                let finer = if me.finer.from <= forming && end <= me.finer.to {
                    me.finer.bars.as_slice()
                } else {
                    keys.iter()
                        .map(|k| &self.cells[k])
                        .filter(|c| c.engine.symbol.ticker == me.engine.symbol.ticker && c.using_demo == me.using_demo)
                        .filter(|c| timeframe_to_ms(&c.engine.timeframe) < span)
                        .min_by_key(|c| timeframe_to_ms(&c.engine.timeframe))
                        .map(Cell::all_bars)
                        .unwrap_or(&[])
                };
                let state = (end, bars.len(), bars.last().copied(), finer.last().copied());
                if me.cut.as_ref() == Some(&state) {
                    continue;
                }
                let shown = cut_bars(bars, &me.engine.timeframe, end, finer);
                let Some(cell) = self.cells.get_mut(key) else { continue };
                let all = cell.full.is_none().then(|| cell.engine.series.bars().to_vec());
                cell.show_replayed(shown, glide);
                if all.is_some() {
                    cell.full = all;
                }
                cell.cut = Some(state);
            }
        }
    }

    fn with_replay<R>(&mut self, f: impl FnOnce(&mut Replay, &[i64]) -> R) -> Option<R> {
        let tab = self.active.0.clone();
        let times = self.replay_times(&tab);
        self.doc.tab_mut(&tab)?.replay.as_mut().map(|r| f(r, &times))
    }

    /// A press while the start bar is picked. Dragging still moves the chart: only a click picks.
    pub(super) fn press_replay_bar(&mut self, key: &ChartKey) {
        self.replay_press = None;
        if !self.replay().is_some_and(|r| r.picking) {
            return;
        }
        let Some(cell) = self.cells.get(key) else { return };
        let crosshair = &cell.view_state.crosshair;
        self.replay_press = crosshair.time_ms.filter(|_| crosshair.visible).map(|t| (key.clone(), t, cell.engine.time_scale.right_offset));
    }

    /// The button came up again: a click sets the start bar.
    pub(super) fn pick_replay_bar(&mut self, key: &ChartKey) {
        let Some((_, time, scroll)) = self.replay_press.take().filter(|p| p.0 == *key) else { return };
        let Some(cell) = self.cells.get_mut(key) else { return };
        if cell.engine.time_scale.right_offset != scroll {
            return;
        }
        self.with_replay(|r, _| r.picking = false);
        let Some(cell) = self.cells.get_mut(key) else { return };
        // The picked bar is shown whole.
        let from = cell.bar_end(time);
        let later = cell.newest().is_some_and(|last| last > from);
        if later && !CALM.load(std::sync::atomic::Ordering::Relaxed) {
            let margin = cell.right_margin();
            cell.view_state.start_rewind(&cell.engine, time, margin);
            self.replay_rewind = Some((key.clone(), from));
        } else {
            self.jump(&key.clone(), from, true);
        }
    }

    /// Starts the replay once the chart has glided to its start bar.
    pub(super) fn follow_rewind(&mut self) {
        let Some((key, from)) = self.replay_rewind.clone() else { return };
        if self.cells.get(&key).is_some_and(|c| !c.view_state.rewound()) {
            return;
        }
        self.replay_rewind = None;
        self.jump(&key, from, true);
        if let Some(cell) = self.cells.get_mut(&key) {
            cell.view_state.end_rewind();
        }
    }

    /// Forgets a start bar on its way.
    fn drop_start(&mut self) {
        (self.replay_press, self.replay_jump, self.replay_owed) = (None, None, false);
        if let Some((key, _)) = self.replay_rewind.take()
            && let Some(cell) = self.cells.get_mut(&key)
        {
            cell.view_state.end_rewind();
        }
    }

    /// Moves the replay of the chart's tab to the moment `from`, or starts it there. History that
    /// is not loaded comes first.
    fn jump(&mut self, key: &ChartKey, from: i64, restart: bool) {
        let reachable = self.can_reach(key);
        let Some(cell) = self.cells.get_mut(key) else { return };
        if let Some(away) = cell.away.take_if(|a| a.home.first().is_some_and(|b| b.time_ms <= from)) {
            (cell.full, cell.reach, cell.cut) = (Some(away.home), None, None);
        }
        let before = cell.all_bars().first().is_none_or(|b| from < b.time_ms);
        if before || cell.away.as_ref().is_some_and(|a| from >= a.to) {
            if reachable {
                self.replay_jump = Some((key.clone(), from, restart));
                self.load_window(key, from);
            } else {
                self.notice = Some(msg("replay.failed", "Could not start the replay there.").into());
            }
            return;
        }
        let whole = cell.bar_end(from);
        let span = timeframe_to_ms(&cell.engine.timeframe);
        let times = self.replay_times(&key.0);
        let Some(r) = self.doc.tab_mut(&key.0).and_then(|t| t.replay.as_mut()) else { return };
        // Without finer bars nothing tells how a bar stood half way: it is shown whole.
        let splits = r.interval != "auto" && timeframe_ms(r.interval) < span;
        match r.seek(if splits { from } else { whole }, &times) {
            Seek::Refused => self.notice = Some(msg("replay.no_later", "Pick a bar before the latest one.").into()),
            Seek::Moved { restart_account } => {
                self.notice = None;
                for (_, cell) in self.cells.iter_mut().filter(|(k, _)| k.0 == key.0) {
                    (cell.replay_moved, cell.cut) = (true, None);
                }
                if restart || restart_account {
                    self.replay_restarted(&key.0);
                }
            }
        }
    }

    fn close_replay(&mut self) {
        self.drop_start();
        let tab = self.active.0.clone();
        if let Some(t) = self.doc.tab_mut(&tab) {
            t.replay = None;
        }
        // The panel of the demo account only follows a replay.
        if self.right_panel == RightPanel::Account {
            self.right_panel = RightPanel::None;
        }
        (self.notice, self.menu, self.goto_input, self.scrub) = (None, None, None, None);
    }

    pub(super) fn update_replay(&mut self, m: ReplayMsg) {
        let now = self.now_ms();
        match m {
            ReplayMsg::Command(ReplayCommand::Toggle) if self.replay().is_some() => self.close_replay(),
            // Its demo account needs tick sizes and values only MetaTrader 5 reports so far.
            ReplayMsg::Command(ReplayCommand::Toggle) if !self.platform.trades() => {}
            ReplayMsg::Command(ReplayCommand::Toggle) => {
                if self.all_bars().is_empty() {
                    self.notice = Some(msg("replay.no_history", "Replay needs loaded chart history.").into());
                    return;
                }
                let interval = self.replay_pick;
                let tab = self.active.0.clone();
                if let Some(t) = self.doc.tab_mut(&tab) {
                    let mut replay = Replay::default();
                    replay.interval = interval;
                    t.replay = Some(replay);
                }
                self.notice = None;
            }
            ReplayMsg::Leave => self.close_replay(),
            ReplayMsg::Command(ReplayCommand::Step) => {
                let tab = self.active.0.clone();
                if self.held(&tab) {
                    self.with_replay(|r, _| r.playing().then(|| r.toggle_play(now)));
                    self.replay_owed = true;
                    return;
                }
                self.with_replay(|r, times| r.step(times));
                self.end_if_done(&tab);
            }
            ReplayMsg::Command(ReplayCommand::SelectBar) => {
                self.drop_start();
                self.with_replay(|r, _| r.picking = !r.picking);
            }
            ReplayMsg::Command(command) => {
                self.with_replay(|r, times| match command {
                    ReplayCommand::Play => r.toggle_play(now),
                    ReplayCommand::StepBack => {
                        r.step_back(times);
                    }
                    ReplayCommand::Faster => r.faster(1, now),
                    ReplayCommand::Slower => r.faster(-1, now),
                    ReplayCommand::Toggle | ReplayCommand::SelectBar | ReplayCommand::Step => {}
                });
            }
            ReplayMsg::Speed(index) => {
                self.with_replay(|r, _| r.set_speed(index, now));
            }
            ReplayMsg::Scrub(at) => self.scrub = Some(at),
            ReplayMsg::ScrubDone => {
                let Some(at) = self.scrub.take() else { return };
                // A press on the thumb that moves nothing is not a seek.
                if self.replay().and_then(Replay::cursor).is_none() || self.settled().is_some_and(|b| b.time_ms == at) {
                    return;
                }
                let key = self.active.clone();
                let from = self.bar_end(at);
                self.jump(&key, from, false);
            }
            ReplayMsg::Interval(interval) => {
                self.menu = None;
                self.replay_pick = interval;
                self.with_replay(|r, _| r.interval = interval);
            }
            ReplayMsg::GoTo(to) => self.go_to(to),
            ReplayMsg::GoToAsk => {
                self.menu = None;
                self.goto_input = Some(to_local_input(self.goto_from(), &self.zone()).replace('T', " "));
            }
            ReplayMsg::GoToInput(text) => self.goto_input = Some(text),
            ReplayMsg::GoToClose => self.goto_input = None,
            ReplayMsg::GoToSubmit => {
                // A date that names no time keeps the dialog open.
                let typed = self.goto_input.as_deref().unwrap_or_default().trim().replace(' ', "T");
                if let Some(t) = from_local_input(&typed, &self.zone()) {
                    self.goto_input = None;
                    self.go_to(GoTo::At(t));
                }
            }
            ReplayMsg::Tick => {
                let shown: Vec<String> = self.doc.windows.iter().map(|w| w.active_tab().id.clone()).collect();
                for tab in shown {
                    if !self.doc.tab(&tab).and_then(|t| t.replay.as_ref()).is_some_and(Replay::playing) {
                        continue;
                    }
                    let times = self.replay_times(&tab);
                    // Faster speeds than the frame rate take several steps in one frame.
                    for _ in 0..10 {
                        if self.held(&tab) {
                            break;
                        }
                        let Some(r) = self.doc.tab_mut(&tab).and_then(|t| t.replay.as_mut()) else { break };
                        let Some(due) = r.due().filter(|&d| d <= now) else { break };
                        let at = if now - due > 500 { now } else { due };
                        if !r.tick(at, &times) {
                            break;
                        }
                    }
                    self.end_if_done(&tab);
                }
            }
        }
    }

    pub fn zone(&self) -> String {
        self.workspace().rest.get("timezone").and_then(|v| v.as_str()).unwrap_or("Etc/UTC").to_string()
    }

    /// Where a jump counts from: the replay's position, or the newest bar before it starts.
    fn goto_from(&self) -> i64 {
        self.replay().and_then(Replay::until).map(|u| u + 1).or_else(|| self.newest()).unwrap_or(0)
    }

    fn go_to(&mut self, to: GoTo) {
        self.menu = None;
        let target = to.target(self.goto_from(), &self.zone());
        if self.newest().is_none_or(|last| target > last) {
            self.notice = Some(msg("replay.past_history", "That time is past the loaded history.").into());
            return;
        }
        self.drop_start();
        self.with_replay(|r, _| r.picking = false);
        let key = self.active.clone();
        self.jump(&key, target - 1, false);
    }
}
