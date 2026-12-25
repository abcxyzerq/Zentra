//! The replay against a made-up terminal: hourly bars with the minutes that make them up.

use std::time::{Duration, Instant};

use tokio::sync::mpsc::{UnboundedReceiver, unbounded_channel};
use zentra_backend::mt5_client::{FeedBar, Mt5Status};
use zentra_chart::{ChartInteraction, CrosshairState};
use zentra_core::timeframe_to_ms;
use zentra_indicators::Request;
use zentra_workspace::replay::GoTo;

use crate::feed::{FeedCommand, FeedEvent};
use crate::state::replay_app::{ReplayCommand, ReplayMsg};
use crate::state::{App, Message, RightPanel};

const MINUTE: i64 = 60_000;
const HOUR: i64 = 60 * MINUTE;
/// A Monday.
const START: i64 = 1_704_067_200_000;
/// Hours the market has.
const HOURS: i64 = 6000;

fn price(minute: i64) -> f64 {
    1.0 + ((minute as f64) / 97.0).sin() * 0.05 + ((minute as f64) / 7.0).cos() * 0.002
}

fn bar(time_ms: i64, span: i64) -> FeedBar {
    let first = (time_ms - START) / MINUTE;
    let prices: Vec<f64> = (first..=first + span / MINUTE).map(price).collect();
    let (open, close) = (prices[0], prices[prices.len() - 1]);
    let (high, low) = (prices.iter().copied().fold(open, f64::max), prices.iter().copied().fold(open, f64::min));
    FeedBar { time_ms, open, high, low, close, volume: (span / MINUTE) as f64 }
}

/// What the terminal answers: the first `limit` bars from a time, or the last ones up to one.
fn answer(r: &Request) -> Vec<FeedBar> {
    let span = timeframe_to_ms(&r.timeframe);
    let end = START + HOURS * HOUR;
    let from = r.from.unwrap_or(START).max(START);
    let from = START + (from - START + span - 1) / span * span;
    let to = r.to.unwrap_or(end).min(end - span);
    let count = if to < from { 0 } else { (to - from) / span + 1 };
    let take = count.min(r.limit as i64);
    let skip = if r.from.is_some() { 0 } else { count - take };
    (skip..skip + take).map(|i| bar(from + i * span, span)).collect()
}

struct Rig {
    app: App,
    wire: UnboundedReceiver<FeedCommand>,
}

impl Rig {
    fn new() -> Self {
        let mut app = App::new_for_test();
        let (tx, wire) = unbounded_channel();
        let _ = app.update(Message::Feed(FeedEvent::Connected(tx)));
        let _ = app.update(Message::Feed(FeedEvent::Status(Mt5Status { terminal_connected: true, hello: None, ops: Vec::new() })));
        let mut rig = Rig { app, wire };
        rig.serve();
        rig.send(Message::SelectTimeframe("60".into()));
        assert_eq!(rig.app.engine.series.bars().last().unwrap().time_ms, START + (HOURS - 1) * HOUR);
        rig
    }

    fn send(&mut self, m: Message) {
        let _ = self.app.update(m);
        self.serve();
    }

    fn replay(&mut self, m: ReplayMsg) {
        self.send(Message::Replay(m));
    }

    fn serve(&mut self) {
        while let Ok(command) = self.wire.try_recv() {
            let event = match command {
                FeedCommand::LoadBars { symbol, tf, limit } => {
                    let bars = answer(&Request { symbol: symbol.clone(), timeframe: tf.clone(), limit, from: None, to: None });
                    FeedEvent::Bars { symbol, tf, bars }
                }
                FeedCommand::Fetch { key, instance, id, requests } => FeedEvent::Fetched { key, instance, id, bars: requests.iter().map(answer).collect() },
                _ => continue,
            };
            let _ = self.app.update(Message::Feed(event));
        }
    }

    fn settle(&mut self) {
        let start = Instant::now();
        for frame in 0..200 {
            if !self.app.cells.values().any(|c| c.view_state.animating()) {
                return;
            }
            self.send(Message::Animate(start + Duration::from_millis(frame * 16)));
        }
        panic!("never stops");
    }

    /// A press and a release on the bar `at`, with a drag of `drag` pixels between.
    fn click(&mut self, at: usize, drag: f32) {
        let time_ms = Some(self.app.engine.series.bars()[at].time_ms);
        self.app.view_state.crosshair = CrosshairState { visible: true, time_ms, bar_index: Some(at), pane_id: "main".into(), ..CrosshairState::default() };
        self.send(Message::Chart(ChartInteraction::Pressed { hide_crosshair: false }));
        if drag != 0.0 {
            self.app.engine.time_scale.right_offset -= f64::from(drag);
        }
        self.send(Message::Chart(ChartInteraction::Released));
    }

    fn cursor(&self) -> Option<i64> {
        self.app.replay().and_then(|r| r.cursor())
    }

    /// The bars on screen are the market's own up to `end`, without a gap, and the last one is
    /// built from its minutes.
    fn check(&self, end: i64) {
        let bars = self.app.engine.series.bars();
        let last = bars.last().unwrap();
        for pair in bars.windows(2) {
            assert_eq!(pair[1].time_ms - pair[0].time_ms, HOUR);
        }
        for b in &bars[..bars.len() - 1] {
            assert_eq!(b.close, bar(b.time_ms, HOUR).close);
        }
        let settled = self.app.settled().unwrap();
        assert_eq!(last.time_ms, settled.time_ms);
        assert!(end > last.time_ms && end <= last.time_ms + HOUR, "{end} {}", last.time_ms);
        let minutes = bar(last.time_ms, end - last.time_ms);
        assert_eq!((settled.close, settled.high, settled.low, settled.volume), (minutes.close, minutes.high, minutes.low, minutes.volume));
    }
}

#[test]
fn a_click_picks_a_drag_does_not_and_the_forming_bar_grows_by_the_minute() {
    let mut r = Rig::new();
    r.replay(ReplayMsg::Command(ReplayCommand::Toggle));
    assert!(r.app.view_state.picking);
    r.click(200, 30.0);
    assert!(r.app.replay().unwrap().picking, "the chart was only moved");

    let picked = r.app.engine.series.bars()[200].time_ms;
    let all = r.app.engine.series.bars().len();
    r.click(200, 0.0);
    assert!(!r.app.view_state.picking);
    // The chart glides there first, with every bar still on it.
    assert_eq!((r.cursor(), r.app.engine.series.bars().len()), (None, all));
    r.settle();
    r.check(picked + HOUR);
    assert_eq!(r.app.engine.time_scale.right_offset, 10.0);
    for minute in 1..=61 {
        r.replay(ReplayMsg::Command(ReplayCommand::Step));
        r.check(picked + HOUR + minute * MINUTE);
    }

    // A reader looking further back is not moved by the next bar.
    r.app.engine.time_scale.right_offset = -40.0;
    for _ in 0..60 {
        r.replay(ReplayMsg::Command(ReplayCommand::Step));
    }
    assert_eq!(r.app.engine.time_scale.right_offset, -41.0);

    r.app.right_panel = RightPanel::Account;
    r.replay(ReplayMsg::Leave);
    assert_eq!(r.app.engine.series.bars().len(), all);
    assert!(r.app.right_panel == RightPanel::None);
}

#[test]
fn the_replay_reaches_far_behind_the_loaded_bars_and_plays_back_up_to_them() {
    let mut r = Rig::new();
    let loaded = r.app.engine.series.bars().to_vec();
    r.replay(ReplayMsg::Command(ReplayCommand::Toggle));
    r.replay(ReplayMsg::Interval("auto"));
    // 1 April 2024, 14:30: more than four thousand hours before the oldest loaded bar.
    let at = START + 91 * 24 * HOUR + 14 * HOUR + 30 * MINUTE;
    assert!(at < loaded[0].time_ms);
    r.replay(ReplayMsg::GoToAsk);
    r.replay(ReplayMsg::GoToInput("1 April".into()));
    r.replay(ReplayMsg::GoToSubmit);
    assert!(r.app.goto_input.is_some(), "no such date");
    r.replay(ReplayMsg::GoToInput("2024-04-01 14:30".into()));
    r.replay(ReplayMsg::GoToSubmit);
    assert!(r.app.goto_input.is_none());
    assert_eq!(r.cursor(), Some(at - 30 * MINUTE));
    r.check(at + 30 * MINUTE);
    assert!(r.app.engine.series.bars().len() >= 100);

    // With minutes the jump is exact.
    r.replay(ReplayMsg::Interval("1"));
    r.replay(ReplayMsg::GoTo(GoTo::At(at)));
    r.replay(ReplayMsg::GoTo(GoTo::Day));
    let day = START + 92 * 24 * HOUR;
    r.check(day);
    r.replay(ReplayMsg::Command(ReplayCommand::Step));
    r.check(day + MINUTE);

    // Another timeframe keeps the place in time.
    r.send(Message::SelectTimeframe("15".into()));
    assert_eq!(r.app.engine.series.bars().last().unwrap().time_ms, day);
    r.send(Message::SelectTimeframe("60".into()));
    r.check(day + MINUTE);

    // On to the present: every bar once, and there the replay ends.
    r.replay(ReplayMsg::Interval("auto"));
    let mut steps = 0;
    while r.cursor().is_some() {
        r.replay(ReplayMsg::Command(ReplayCommand::Step));
        steps += 1;
        assert!(steps < HOURS, "stuck at {:?}", r.cursor());
        if steps % 500 == 0 && r.cursor().is_some() {
            let last = r.app.engine.series.bars().last().unwrap().time_ms;
            r.check(last + HOUR);
        }
    }
    // The first step also completes the bar a minute into which it stood.
    assert_eq!(steps, HOURS - 92 * 24 - 1, "each step showed one bar");
    assert!(r.app.replay().is_some(), "its bar stays");
    assert_eq!(r.app.engine.series.bars().last(), loaded.last());
}

#[test]
fn a_replay_starts_only_where_there_is_something_to_play() {
    let mut r = Rig::new();
    r.replay(ReplayMsg::Command(ReplayCommand::Toggle));
    let last = r.app.engine.series.bars().len() - 1;
    r.click(last, 0.0);
    assert_eq!((r.cursor(), r.app.notice.as_deref()), (None, Some("Pick a bar before the latest one.")));
    // Before the market's first bar there is nothing.
    r.replay(ReplayMsg::GoTo(GoTo::At(START - 40 * 24 * HOUR)));
    assert_eq!((r.cursor(), r.app.notice.as_deref()), (None, Some("Could not start the replay there.")));
    assert_eq!(r.app.engine.series.bars().len(), last + 1);
}

#[test]
fn charts_side_by_side_replay_on_one_clock() {
    let mut r = Rig::new();
    r.send(Message::SetLayout(zentra_workspace::grid::LayoutId::TwoH));
    let other = r.app.cells.keys().find(|k| **k != r.app.active).unwrap().clone();
    r.send(Message::In(*r.app.windows.values().next().unwrap(), Box::new(Message::SelectTimeframe("60".into()))));
    let main = r.app.active.clone();
    r.app.active = other.clone();
    r.send(Message::SelectTimeframe("5".into()));
    let (coarse, fine) = if r.app.cells[&main].engine.timeframe == "60" { (main, other) } else { (other, main) };
    assert_eq!((r.app.cells[&coarse].engine.timeframe.as_str(), r.app.cells[&fine].engine.timeframe.as_str()), ("60", "5"));
    r.replay(ReplayMsg::Command(ReplayCommand::Toggle));
    r.replay(ReplayMsg::Interval("15"));
    let at = START + 5990 * HOUR;
    r.replay(ReplayMsg::GoTo(GoTo::At(at)));
    let last = |r: &Rig, k| r.app.cells[k].settled().unwrap();
    assert_eq!((last(&r, &coarse).time_ms, last(&r, &fine).time_ms), (at - HOUR, at - 5 * MINUTE));
    r.replay(ReplayMsg::Command(ReplayCommand::Step));
    // A quarter of an hour: three bars on one, a quarter of a bar on the other.
    assert_eq!((last(&r, &coarse).time_ms, last(&r, &fine).time_ms), (at, at + 10 * MINUTE));
    assert_eq!(last(&r, &coarse).close, last(&r, &fine).close);
}
