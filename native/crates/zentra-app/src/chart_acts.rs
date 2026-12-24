//! What the buttons on the chart do: zoom, the way back to the newest bar, and the panes.

use zentra_chart::ChartInteraction;
use zentra_core::PriceScaleMode;

use super::{App, Cell, ChartKey, Message};

/// The room right of the newest bar, in bars.
const AHEAD: f64 = 10.0;

#[derive(Debug, Clone, PartialEq)]
pub enum ChartAct {
    Zoom(bool),
    Reset,
    Latest,
    Log,
    Pane(String, PaneAct),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaneAct {
    Up,
    Down,
    Collapse,
    Maximize,
    Auto,
    Invert,
}

impl Cell {
    /// The newest bar is right of what is on screen.
    pub fn behind(&self) -> bool {
        self.engine.time_scale.right_offset < -0.5
    }

    pub fn show_latest(&mut self) {
        self.view_state.drawings.drop_ruler();
        let from = zentra_chart::view_of(&self.engine);
        self.engine.time_scale.right_offset = AHEAD;
        self.refit();
        self.view_state.glide_from(&mut self.engine, from);
    }

    fn pane_act(&mut self, pane: &str, act: PaneAct) {
        match act {
            PaneAct::Up | PaneAct::Down => {
                self.engine.panes.move_pane(pane, act == PaneAct::Up);
            }
            PaneAct::Collapse => self.engine.panes.toggle_collapse(pane),
            PaneAct::Maximize => self.engine.panes.toggle_maximize(pane),
            PaneAct::Auto => {
                let scale = self.engine.price_scale_mut(pane);
                scale.auto_scale = !scale.auto_scale;
            }
            PaneAct::Invert => {
                let scale = self.engine.price_scale_mut(pane);
                scale.inverted = !scale.inverted;
            }
        }
        self.view_state.drawings.drop_ruler();
        self.refit();
    }
}

impl App {
    pub(super) fn chart_act(&mut self, key: ChartKey, act: ChartAct) -> iced::Task<Message> {
        // The commands work on the active chart.
        self.activate(key);
        self.menu = None;
        let next = match act {
            ChartAct::Zoom(closer) => {
                let width = self.view_state.last_plot_size.0;
                let factor = if closer { 1.25 } else { 0.8 };
                Message::Chart(ChartInteraction::ZoomTime { factor, anchor_x: width, plot_width: width })
            }
            ChartAct::Reset => Message::FitView,
            ChartAct::Latest => {
                self.show_latest();
                return iced::Task::none();
            }
            ChartAct::Log => {
                let log = self.engine.options.price_scale_mode == PriceScaleMode::Logarithmic;
                Message::SelectScaleMode(if log { PriceScaleMode::Linear } else { PriceScaleMode::Logarithmic })
            }
            ChartAct::Pane(pane, act) => {
                // A row or a button may have moved away from under the pointer.
                self.legend_hover = None;
                self.pane_act(&pane, act);
                return iced::Task::none();
            }
        };
        self.handle(next)
    }
}
