//! What the buttons of the indicator rows do.

use serde_json::json;

use super::cell::Place;
use super::dialogs::DialogMsg;
use super::{App, ChartKey, Menu, Message};

/// Stands for the volume among the indicators' instances.
pub use zentra_chart::VOLUME;

#[derive(Debug, Clone, PartialEq)]
pub enum LegendMsg {
    /// The pointer came onto a row (or another control of that chart), or left it.
    Hover(String, bool),
    Toggle(String),
    Settings(String),
    Remove(String),
    /// Opens or closes the "Move to panel" menu of a row.
    MoveMenu(String),
    Move(String, Place),
    /// The right button on a row.
    Menu(String),
    /// One layer to the front (true) or to the back.
    Stack(String, bool),
    /// Shows or hides every indicator's values.
    Values,
    /// Hides the rows behind their count, and brings them back.
    Fold,
}

impl App {
    pub fn update_legend(&mut self, key: ChartKey, m: LegendMsg) {
        if let LegendMsg::Hover(instance, on) = m {
            let row = Some((key, instance));
            if on {
                self.legend_hover = row;
            } else if self.legend_hover == row {
                self.legend_hover = None;
            }
            return;
        }
        // The other handlers work on the active chart.
        self.activate(key);
        let next = match m {
            LegendMsg::Fold => {
                self.view_state.folded = !self.view_state.folded;
                return;
            }
            LegendMsg::Toggle(i) if i == VOLUME => {
                let hidden = self.view_state.palette.volume_height == 0.0;
                return self.set_volume([("hidden".to_string(), json!(!hidden))]);
            }
            LegendMsg::Settings(i) if i == VOLUME => Message::Dialog(DialogMsg::OpenVolume),
            LegendMsg::Toggle(i) => Message::ToggleIndicatorVisible(i),
            LegendMsg::Settings(i) => Message::Dialog(DialogMsg::OpenIndicator(i)),
            LegendMsg::Remove(i) => {
                self.legend_hover = None;
                if i == VOLUME { Message::ToggleVolume } else { Message::RemoveIndicator(i) }
            }
            LegendMsg::MoveMenu(i) => {
                let row = Some((self.active.clone(), i));
                self.legend_move = if self.legend_move == row { None } else { row };
                return;
            }
            LegendMsg::Move(i, to) => {
                (self.legend_move, self.legend_hover) = (None, None);
                self.move_indicator(&i, to);
                self.refit();
                self.store_indicators();
                return;
            }
            LegendMsg::Menu(i) => {
                self.menu_at = self.pointer_at();
                self.menu = Some(Menu::Legend(i));
                return;
            }
            LegendMsg::Stack(i, up) => {
                self.menu = None;
                self.restack(&i, up);
                let z = self.view_state.z_of(VOLUME);
                self.edit_chart(|rest| _ = rest.insert("volumeZ".into(), json!(z)));
                self.store_indicators();
                return;
            }
            LegendMsg::Values => {
                self.menu = None;
                let on = self.view_state.legend.1;
                Message::Dialog(DialogMsg::Pref(super::prefs::PrefMsg::Set("indicatorValues", json!(!on))))
            }
            LegendMsg::Hover(..) => return,
        };
        let _ = self.update(next);
    }

    /// Gives the volume's colours and height back to the style.
    pub fn reset_volume(&mut self) {
        let mut volume = self.chart_config()["volume"].as_object().cloned().unwrap_or_default();
        volume.retain(|key, _| key == "hidden");
        self.set_config("volume", volume.into());
        self.share();
    }

    /// Changes the look of the volume on every chart that shares its settings.
    pub fn set_volume(&mut self, changes: impl IntoIterator<Item = (String, serde_json::Value)>) {
        let mut volume = self.chart_config()["volume"].as_object().cloned().unwrap_or_default();
        volume.extend(changes);
        self.set_config("volume", volume.into());
        self.share();
    }
}
