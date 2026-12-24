//! The plan of one tab's replay. `times` are the open times of the updates one step can reveal
//! (chart bars, or the finer interval's bars), ascending. The caller passes the clock in.

use crate::time::{Session, next_day, next_session_open, next_week};

pub const SPEEDS: [(&str, i64); 11] = [
    ("0.1x", 10_000), ("0.25x", 4_000), ("0.5x", 2_000), ("1x", 1_000), ("2x", 500), ("3x", 333),
    ("5x", 200), ("10x", 100), ("20x", 50), ("50x", 20), ("100x", 10),
];
pub const INTERVALS: [&str; 10] = ["1", "3", "5", "10", "15", "30", "60", "240", "D", "auto"];

/// Duration of a timeframe, seconds ones (`15S`) included.
pub fn timeframe_ms(tf: &str) -> i64 {
    match tf.strip_suffix(['S', 's']).and_then(|n| n.parse::<i64>().ok()) {
        Some(n) => n.saturating_mul(1000),
        None => zentra_core::timeframe_to_ms(tf),
    }
}

/// Only an interval finer than some chart's timeframe splits bars.
pub fn interval_enabled(interval: &str, chart_timeframes: &[&str]) -> bool {
    let coarsest = chart_timeframes.iter().map(|t| timeframe_ms(t)).max().unwrap_or(0);
    interval == "auto" || timeframe_ms(interval) < coarsest
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GoTo {
    Session(Option<Session>),
    Day,
    Week,
    At(i64),
}

impl GoTo {
    /// The time meant, counted from `from`. The replay stops just before it, so the bar opening
    /// there is the next one shown.
    pub fn target(self, from: i64, zone: &str) -> i64 {
        match self {
            GoTo::Session(s) => next_session_open(from, s),
            GoTo::Day => next_day(from, zone),
            GoTo::Week => next_week(from, zone),
            GoTo::At(t) => t,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Replay {
    /// Waiting for a click on the start bar.
    pub picking: bool,
    cursor: Option<i64>,
    /// Everything up to this moment has happened, nothing after it.
    until: i64,
    /// How much time one update adds where several charts share the clock; 0 goes from update to
    /// update.
    pub stride: i64,
    playing: bool,
    speed: usize,
    pub interval: &'static str,
    due: i64,
}

impl Default for Replay {
    fn default() -> Self {
        Self { picking: true, cursor: None, until: 0, stride: 0, playing: false, speed: 3, interval: "1", due: 0 }
    }
}

impl Replay {
    /// The open time of the last update shown.
    pub fn cursor(&self) -> Option<i64> {
        self.cursor
    }

    /// The last moment that has happened.
    pub fn until(&self) -> Option<i64> {
        self.cursor.map(|_| self.until)
    }

    /// The last bar was shown: the replay is over, its controls stay.
    pub fn finish(&mut self) {
        (self.cursor, self.playing) = (None, false);
    }

    pub fn playing(&self) -> bool {
        self.playing
    }

    pub fn speed(&self) -> (&'static str, i64) {
        SPEEDS[self.speed]
    }

    pub fn set_speed(&mut self, index: usize, now: i64) {
        self.speed = index.min(SPEEDS.len() - 1);
        if self.playing {
            self.due = now.saturating_add(SPEEDS[self.speed].1);
        }
    }

    pub fn faster(&mut self, by: isize, now: i64) {
        self.set_speed(self.speed.saturating_add_signed(by), now);
    }

    /// How many of `times` may be seen: nothing after the replay position, anywhere.
    pub fn visible_len(&self, times: &[i64]) -> usize {
        self.cursor.map_or(times.len(), |_| times.partition_point(|&t| t <= self.until))
    }

    pub fn remaining(&self, times: &[i64]) -> usize {
        times.len() - self.visible_len(times)
    }

    /// Shows everything up to the moment `from`. False (and no change) when none is, or when
    /// nothing would be left to play.
    pub fn seek(&mut self, from: i64, times: &[i64]) -> Seek {
        let n = times.partition_point(|&t| t <= from);
        if n == 0 || n == times.len() {
            return Seek::Refused;
        }
        let back = self.cursor.is_some_and(|c| times[n - 1] < c);
        self.cursor = Some(times[n - 1]);
        self.until = from;
        self.playing = false;
        Seek::Moved { restart_account: back }
    }

    /// The start bar was clicked. A new start bar is a new session on a fresh demo account.
    pub fn pick(&mut self, bar_time: i64, times: &[i64]) -> Seek {
        self.picking = false;
        match self.seek(bar_time, times) {
            Seek::Refused => Seek::Refused,
            Seek::Moved { .. } => Seek::Moved { restart_account: true },
        }
    }

    pub fn toggle_play(&mut self, now: i64) {
        if self.cursor.is_some() {
            self.playing = !self.playing;
            self.due = now.saturating_add(SPEEDS[self.speed].1);
        }
    }

    fn advance(&mut self, times: &[i64]) -> bool {
        let next = self.visible_len(times);
        if self.cursor.is_none() || next == times.len() {
            return false;
        }
        // An update has happened once the next one opens. A closed market is skipped.
        self.until = match self.stride {
            0 => times.get(next + 1).map_or(i64::MAX - 1, |t| t - 1),
            stride => (self.until + 1).max(times[next]).saturating_add(stride - 1),
        };
        self.cursor = Some(times[self.visible_len(times) - 1]);
        true
    }

    /// Forward one update; pauses.
    pub fn step(&mut self, times: &[i64]) -> bool {
        self.playing = false;
        self.advance(times)
    }

    /// Back one update. The demo account cannot go back in time, so it starts over.
    pub fn step_back(&mut self, times: &[i64]) -> Seek {
        self.playing = false;
        let Some(c) = self.cursor else { return Seek::Refused };
        let before = times.partition_point(|&t| t < c);
        if before == 0 {
            return Seek::Refused;
        }
        self.cursor = Some(times[before - 1]);
        self.until = c - 1;
        Seek::Moved { restart_account: true }
    }

    /// While playing, reveals one update when one is due. A late caller does not catch up.
    pub fn tick(&mut self, now: i64, times: &[i64]) -> bool {
        if !self.playing || now < self.due {
            return false;
        }
        let moved = self.advance(times);
        self.due = now.saturating_add(SPEEDS[self.speed].1);
        if self.remaining(times) == 0 {
            self.playing = false;
        }
        moved
    }

    /// When the next tick is due, for the caller's timer.
    pub fn due(&self) -> Option<i64> {
        self.playing.then_some(self.due)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Seek {
    Refused,
    Moved { restart_account: bool },
}
