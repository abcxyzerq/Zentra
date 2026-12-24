//! The quick wheel over a window, and the pointer and Alt events it needs.

use std::time::Duration;

use iced::keyboard::{self, key::Named};
use iced::mouse;
use iced::{Event, Task, event, window};
use zentra_drawings::{TOOLS, tool};
use zentra_workspace::wheel::{CURSOR, Item, Mode, Outcome, timeframe_items, tool_items};

use super::drawing_app::DrawingMsg;
use super::i18n::msg;
use super::{App, Message};

/// What the ring holds before anything is starred, in this app's tool ids.
const STARTER: [&str; 9] = ["trendline", "hline", "vline", "ray", "rect", "fib-retracement", "parallel-channel", "text", "brush"];

#[derive(Debug, Clone)]
pub enum WheelMsg {
    Due,
    Click(f32, f32),
    Close,
}

pub fn pointer_event(event: Event, _status: event::Status, window: window::Id) -> Option<Message> {
    match event {
        Event::Mouse(mouse::Event::CursorMoved { position }) => Some(Message::Pointer(window, position)),
        Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => Some(Message::PointerReleased),
        Event::Keyboard(keyboard::Event::KeyReleased { key: keyboard::Key::Named(Named::Alt), .. }) => {
            Some(Message::AltReleased(window))
        }
        Event::Window(window::Event::Unfocused) => Some(Message::Wheel(WheelMsg::Close)),
        _ => None,
    }
}

pub fn tool_label(t: &zentra_drawings::Tool) -> &'static str {
    super::i18n::msg(t.name_id, t.name)
}

impl App {
    fn wheel_items(&self, mode: Mode) -> Vec<Item> {
        match mode {
            Mode::Tools => {
                let tools: Vec<(&str, &str)> = TOOLS.iter().map(|t| (t.id, tool_label(t))).collect();
                let manager = &self.view_state.drawings.manager;
                let mut starred: Vec<&str> = manager.settings.favourites.iter().map(String::as_str).collect();
                if starred.is_empty() {
                    starred = STARTER.to_vec();
                }
                let mut items = tool_items(&tools, &starred, manager.tool());
                for item in &mut items {
                    if item.id == CURSOR {
                        item.label = msg("wheel.cursor", "Cursor").into();
                    }
                }
                items
            }
            Mode::Timeframes => {
                let starred = self.favorite_timeframes();
                timeframe_items(&starred.iter().map(String::as_str).collect::<Vec<_>>(), &self.engine.timeframe)
            }
        }
    }

    pub(super) fn alt_pressed(&mut self, window: window::Id) -> Task<Message> {
        if self.favorites_bar() || self.dialog.is_some() || self.drawing_ui.editor.is_some() || self.renaming.is_some() {
            return Task::none();
        }
        self.focus = self.doc_window(window);
        self.wheel_window = Some(window);
        let now = self.now_ms();
        self.wheel.alt_down(now);
        Task::perform(
            async { tokio::time::sleep(Duration::from_millis(zentra_workspace::wheel::HOLD_MS as u64 + 5)).await },
            |_| Message::Wheel(WheelMsg::Due),
        )
    }

    pub(super) fn alt_released(&mut self, window: window::Id) -> Task<Message> {
        if self.wheel_window != Some(window) {
            return Task::none();
        }
        let outcome = self.wheel.alt_up();
        self.wheel_outcome(outcome)
    }

    pub(super) fn update_wheel(&mut self, m: WheelMsg) -> Task<Message> {
        match m {
            WheelMsg::Due => {
                if self.wheel.due(self.now_ms()) {
                    let items = self.wheel_items(Mode::Tools);
                    let window = self.wheel_window;
                    let size = window.and_then(|w| self.sizes.get(&w)).copied().unwrap_or(iced::Size::new(1440.0, 900.0));
                    let at = window.and_then(|w| self.pointer.get(&w)).copied();
                    let at = at.unwrap_or(iced::Point::new(size.width / 2.0, size.height / 2.0));
                    self.wheel.show(at.x, at.y, size.width, size.height, items);
                }
                Task::none()
            }
            WheelMsg::Click(x, y) => {
                let outcome = self.wheel.click(x, y);
                self.wheel_outcome(outcome)
            }
            WheelMsg::Close => {
                self.wheel.close();
                Task::none()
            }
        }
    }

    fn wheel_outcome(&mut self, outcome: Outcome) -> Task<Message> {
        match outcome {
            Outcome::Pick(Mode::Tools, id) => {
                let next = tool(&id).map(|t| t.id);
                if let Some(id) = next {
                    if self.view_state.drawings.manager.tool() != Some(id) {
                        self.update_drawing(DrawingMsg::Tool(id));
                    }
                } else {
                    self.view_state.drawings.set_tool(None);
                }
            }
            Outcome::Pick(Mode::Timeframes, tf) => return self.handle(Message::SelectTimeframe(tf)),
            Outcome::SwitchMode(mode) => {
                let items = self.wheel_items(mode);
                self.wheel.switch(mode, items);
            }
            Outcome::Nothing | Outcome::Closed => {}
        }
        Task::none()
    }
}
