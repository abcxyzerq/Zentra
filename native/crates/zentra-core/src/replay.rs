use serde::{Deserialize, Serialize};

use crate::types::Ohlcv;

/// Playback status for bar-by-bar replay.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ReplayStatus {
    #[default]
    Idle,
    Paused,
    Playing,
}

/// Pure state machine for stepping through historical bars.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReplayEngine {
    status: ReplayStatus,
    cursor_index: Option<usize>,
    bars_per_sec: f64,
}

impl Default for ReplayEngine {
    fn default() -> Self {
        Self {
            status: ReplayStatus::Idle,
            cursor_index: None,
            bars_per_sec: 1.0,
        }
    }
}

impl ReplayEngine {
    pub fn new() -> Self {
        Self::default()
    }

    #[inline]
    pub fn status(&self) -> ReplayStatus {
        self.status
    }

    #[inline]
    pub fn is_active(&self) -> bool {
        self.status != ReplayStatus::Idle
    }

    #[inline]
    pub fn cursor_index(&self) -> Option<usize> {
        self.cursor_index
    }

    #[inline]
    pub fn bars_per_sec(&self) -> f64 {
        self.bars_per_sec
    }

    /// Enters replay paused at `idx` (clamped to `total_bars - 1`).
    pub fn start_at_index(&mut self, idx: usize, total_bars: usize) {
        if total_bars == 0 {
            self.exit();
            return;
        }
        self.cursor_index = Some(idx.min(total_bars - 1));
        self.status = ReplayStatus::Paused;
    }

    /// Advances the replay cursor forward by `count` bars. Returns `true` if the cursor moved.
    pub fn step_forward(&mut self, count: usize, total_bars: usize) -> bool {
        if total_bars == 0 {
            return false;
        }
        let Some(cur) = self.cursor_index else {
            return false;
        };
        let max_idx = total_bars - 1;
        let next = cur.saturating_add(count).min(max_idx);
        let moved = next != cur;
        self.cursor_index = Some(next);
        if next == max_idx && self.status == ReplayStatus::Playing {
            self.status = ReplayStatus::Paused;
        }
        moved
    }

    /// Steps the replay cursor backward by `count` bars. Returns `true` if the cursor moved.
    pub fn step_back(&mut self, count: usize) -> bool {
        let Some(cur) = self.cursor_index else {
            return false;
        };
        let next = cur.saturating_sub(count);
        let moved = next != cur;
        self.cursor_index = Some(next);
        moved
    }

    pub fn play(&mut self) {
        if self.cursor_index.is_some() {
            self.status = ReplayStatus::Playing;
        }
    }

    pub fn pause(&mut self) {
        if self.cursor_index.is_some() {
            self.status = ReplayStatus::Paused;
        }
    }

    pub fn set_speed(&mut self, bars_per_sec: f64) {
        if bars_per_sec.is_finite() {
            self.bars_per_sec = bars_per_sec.clamp(0.1, 60.0);
        }
    }

    pub fn exit(&mut self) {
        self.status = ReplayStatus::Idle;
        self.cursor_index = None;
    }

    /// Shifts the replay cursor forward by `delta` when older historical bars are prepended.
    pub fn shift_cursor(&mut self, delta: usize) {
        if let Some(cur) = self.cursor_index {
            self.cursor_index = Some(cur.saturating_add(delta));
        }
    }

    /// Slices `all_bars` down to the bars visible under the current replay state.
    #[inline]
    pub fn visible_bars<'a>(&self, all_bars: &'a [Ohlcv]) -> &'a [Ohlcv] {
        if self.status == ReplayStatus::Idle {
            return all_bars;
        }
        let Some(idx) = self.cursor_index else {
            return all_bars;
        };
        if all_bars.is_empty() {
            return all_bars;
        }
        let end = (idx + 1).min(all_bars.len());
        &all_bars[..end]
    }
}
