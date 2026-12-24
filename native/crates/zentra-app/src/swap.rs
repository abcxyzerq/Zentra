//! Two charts of a layout change places: the ⇄ button of one is dragged onto the other. A click
//! without a drag still swaps with the next chart.

use iced::widget::mouse_area;
use iced::{Element, Point, mouse, window};
use zentra_chart::ChartPalette;

use super::{App, ChartKey, Message};

/// Pointer travel that turns a press into a drag.
const DRAG_PX: f32 = 4.0;

pub struct SwapDrag {
    from: ChartKey,
    /// The OS window the press was in.
    window: Option<window::Id>,
    at: Option<Point>,
    moved: bool,
    /// The chart under the pointer.
    over: Option<String>,
}

#[derive(Debug, Clone)]
pub enum SwapMsg {
    Grab(ChartKey),
    Enter(String),
    Leave(String),
}

impl App {
    pub(super) fn update_swap(&mut self, m: SwapMsg) {
        match (m, &mut self.swap_drag) {
            (SwapMsg::Grab(from), drag) => {
                let window = self.windows.get(&self.focus).copied();
                let at = window.and_then(|w| self.pointer.get(&w).copied());
                *drag = Some(SwapDrag { from, window, at, moved: false, over: None });
            }
            (SwapMsg::Enter(id), Some(drag)) => drag.over = Some(id),
            // Only the chart that was left: the next one may have reported itself first.
            (SwapMsg::Leave(id), Some(drag)) if drag.over.as_ref() == Some(&id) => drag.over = None,
            _ => {}
        }
    }

    pub(super) fn swap_moved(&mut self, window: window::Id, at: Point) {
        if let Some(drag) = &mut self.swap_drag
            && drag.window.is_none_or(|w| w == window)
        {
            let from = *drag.at.get_or_insert(at);
            drag.moved |= from.distance(at) > DRAG_PX;
        }
    }

    /// The button came up: swaps with the chart under the pointer; anywhere else cancels.
    pub(super) fn drop_swap(&mut self) -> Option<Message> {
        let drag = self.swap_drag.take()?;
        if !drag.moved {
            return Some(Message::SwapCell(drag.from));
        }
        let to = drag.over.filter(|to| *to != drag.from.1)?;
        self.activate(drag.from.clone());
        self.edit_workspace(|ws| ws.swap(&drag.from.1, &to));
        None
    }

    /// The pointer's shape while something of window `id` is dragged by it.
    pub(crate) fn drag_shape(&self, id: iced::window::Id) -> Option<mouse::Interaction> {
        use mouse::Interaction as Shape;
        if let Some(split) = self.split.as_ref().filter(|s| s.window == id) {
            return Some(match split.axis {
                super::Axis::Columns => Shape::ResizingColumn,
                super::Axis::Rows => Shape::ResizingRow,
            });
        }
        if self.panel_grab == Some(id) || self.journal.grab.is_some() {
            return Some(Shape::ResizingColumn);
        }
        if self.dialog_grab.is_some() || matches!(self.drawing_ui.grab, Some((super::drawing_app::Grab::Dialog { .. }, _))) {
            return Some(Shape::Move);
        }
        let held = self.swap_drag.is_some()
            || self.fav_grab.is_some()
            || self.drawing_ui.grab.is_some()
            || self.fav_drag.as_ref().is_some_and(|d| d.moving)
            || self.tab_drag.as_ref().is_some_and(|d| d.moving);
        held.then_some(Shape::Grabbing)
    }

    /// Over chart `id` while a swap is dragged: it reports the pointer and marks the drop.
    pub(crate) fn swap_target<'a>(&self, tab: &str, id: &str, p: ChartPalette) -> Option<Element<'a, Message>> {
        let drag = self.swap_drag.as_ref().filter(|d| d.from.0 == tab)?;
        let marked = drag.moved && drag.over.as_deref() == Some(id) && drag.from.1 != id;
        let face = crate::icons::drop_mark::drop_mark(marked.then_some((p.text, p.bright)));
        Some(
            mouse_area(face)
                .interaction(mouse::Interaction::Grabbing)
                .on_enter(Message::Swap(SwapMsg::Enter(id.to_string())))
                .on_move({
                    let id = id.to_string();
                    move |_| Message::Swap(SwapMsg::Enter(id.clone()))
                })
                .on_exit(Message::Swap(SwapMsg::Leave(id.to_string())))
                .into(),
        )
    }
}
