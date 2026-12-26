//! The window's own frame: its buttons in the header, dragging, and resizing at the edges.

use std::time::{Duration, Instant};

use iced::widget::{Space, column, container, mouse_area, row};
use iced::window::{self, Direction};
use iced::{Color, Element, Length, Subscription, Task, mouse};
use zentra_chart::ChartPalette;

use crate::icons::button::{self, button};
use crate::icons::glyphs::{self, glyph};
use crate::state::{App, Message};

/// Width of one window button; the header has three at its right end.
const BUTTON: f32 = 46.0;
pub const BUTTONS: f32 = 3.0 * BUTTON;
/// Height of the header.
pub const HEADER: f32 = 36.0;
/// How far from the window's edge a press resizes it.
const EDGE: f32 = 5.0;
const CORNER: f32 = 12.0;
const DOUBLE_PRESS: Duration = Duration::from_millis(450);

#[derive(Debug, Clone)]
pub enum FrameMsg {
    /// A press on an empty part of the header: moves the window, or maximizes it when pressed twice.
    Grab,
    Minimize,
    Maximize,
    Close,
    Resize(Direction),
    Maximized(bool),
    Scale(f32),
}

/// What the app knows of one OS window.
#[derive(Debug, Clone, Copy)]
pub struct Frame {
    pub maximized: bool,
    /// Physical per logical pixel.
    pub scale: f32,
    pressed: Option<Instant>,
}

impl Default for Frame {
    fn default() -> Self {
        Self { maximized: false, scale: 1.0, pressed: None }
    }
}

impl Frame {
    /// Whether this press is the second of a double press.
    fn press(&mut self, now: Instant) -> bool {
        let twice = self.pressed.is_some_and(|before| now.duration_since(before) < DOUBLE_PRESS);
        self.pressed = (!twice).then_some(now);
        twice
    }

    pub fn update(&mut self, id: window::Id, message: FrameMsg) -> Task<Message> {
        match message {
            FrameMsg::Grab => {
                if self.press(Instant::now()) {
                    return window::toggle_maximize(id);
                }
                return window::drag(id);
            }
            FrameMsg::Minimize => return window::minimize(id, true),
            FrameMsg::Maximize => return window::toggle_maximize(id),
            FrameMsg::Close => return Task::done(Message::WindowCloseRequested(id)),
            FrameMsg::Resize(direction) => return window::drag_resize(id, direction),
            FrameMsg::Maximized(on) => self.maximized = on,
            FrameMsg::Scale(scale) => {
                self.scale = scale;
                zentra_chart::set_pixel_scale(scale);
            }
        }
        Task::none()
    }
}

pub fn settings(first: bool, maximized: bool) -> window::Settings {
    let size = if first { (1440.0, 900.0) } else { (1100.0, 720.0) };
    #[allow(unused_mut)]
    let mut settings = window::Settings {
        size: size.into(),
        maximized,
        min_size: Some((960.0, 600.0).into()),
        decorations: false,
        icon: window::icon::from_rgba(include_bytes!("../assets/icon-64.rgba").to_vec(), 64, 64).ok(),
        // Drawings and the workspace are saved before a window closes.
        exit_on_close_request: false,
        ..Default::default()
    };
    #[cfg(windows)]
    {
        settings.platform_specific.undecorated_shadow = true;
    }
    settings
}

fn with_handle(id: window::Id, act: impl FnOnce(isize) + Send + 'static) -> Task<Message> {
    use window::raw_window_handle::RawWindowHandle;
    window::run(id, |w| {
        if let Ok(RawWindowHandle::Win32(h)) = w.window_handle().map(|h| h.as_raw()) {
            act(h.hwnd.get());
        }
    })
    .discard()
}

/// Shows the hand that grabs and the other pointers the system does not have.
pub fn show_pointer(window: &iced_winit::winit::window::Window, shape: iced::mouse::Interaction) {
    use iced::mouse::Interaction;
    use iced_winit::winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use zentra_backend::shell::Pointer;
    let own = match shape {
        Interaction::Grab => Some(Pointer::Grab),
        Interaction::Grabbing => Some(Pointer::Grabbing),
        Interaction::ResizingColumn => Some(Pointer::Column),
        Interaction::ResizingRow => Some(Pointer::Row),
        Interaction::ZoomIn => Some(Pointer::ZoomIn),
        _ => None,
    };
    if let Ok(RawWindowHandle::Win32(handle)) = window.window_handle().map(|h| h.as_raw()) {
        zentra_backend::shell::show_pointer(handle.hwnd.get(), own);
    }
}

/// Opens a window, then reads its scale.
pub fn open(settings: window::Settings) -> (window::Id, Task<Message>) {
    let (id, open) = window::open(settings);
    (id, open.then(|id| Task::batch([window::scale_factor(id).map(move |s| Message::Frame(id, FrameMsg::Scale(s))), offer_layouts(id)])))
}

/// Brings a window back from the taskbar and to the front.
pub fn show(id: window::Id) -> Task<Message> {
    Task::batch([window::minimize(id, false), window::gain_focus(id)])
}

/// The size, the scale and the close button of every window.
pub fn events() -> [Subscription<Message>; 3] {
    [
        window::close_requests().map(Message::WindowCloseRequested),
        window::resize_events().map(|(id, size)| Message::WindowResized(id, size)),
        iced::event::listen_with(|event, _, id| match event {
            iced::Event::Window(window::Event::Rescaled(scale)) => Some(Message::Frame(id, FrameMsg::Scale(scale))),
            _ => None,
        }),
    ]
}

/// The snap layouts of Windows open over the maximize button.
fn offer_layouts(id: window::Id) -> Task<Message> {
    with_handle(id, |hwnd| zentra_backend::shell::offer_layouts(hwnd, BUTTON, HEADER))
}

impl App {
    /// The taskbar button shows how far a sweep is, and lights up when the reader is elsewhere and
    /// it is done, an order was filled or an alert went off.
    pub(super) fn follow_taskbar(&mut self) -> Task<Message> {
        let percent = self.backtest.running.as_ref().map(|p| if p.total == 0 { 0 } else { (p.done * 100 / p.total) as u32 });
        let Some(&id) = self.doc.windows.first().and_then(|w| self.windows.get(&w.id)) else { return Task::none() };
        let mut tasks = Vec::new();
        if percent != self.taskbar {
            self.attention |= percent.is_none();
            self.taskbar = percent;
            tasks.push(with_handle(id, move |hwnd| zentra_backend::shell::set_progress(hwnd, percent)));
        }
        if std::mem::take(&mut self.attention) {
            // Nothing happens to a window that is in use already.
            tasks.push(window::request_user_attention(id, Some(window::UserAttention::Informational)));
        }
        Task::batch(tasks)
    }

    pub(super) fn update_frame(&mut self, id: window::Id, message: FrameMsg) -> Task<Message> {
        self.frames.entry(id).or_default().update(id, message)
    }

    /// Every chart draws for the pixels of the window it is in.
    pub(super) fn follow_scale(&mut self) {
        for window in &self.doc.windows {
            let Some(scale) = self.windows.get(&window.id).and_then(|id| self.frames.get(id)).map(|f| f.scale) else { continue };
            for ((tab, _), cell) in &mut self.cells {
                if cell.view_state.scale_factor != scale && window.tabs.iter().any(|t| t.id == *tab) {
                    cell.view_state.scale_factor = scale;
                    cell.view_state.invalidate_base();
                }
            }
        }
    }
}

pub fn buttons<'a>(id: window::Id, maximized: bool, p: ChartPalette) -> Element<'a, Message> {
    let one = |shape: &'static glyphs::Shape, message: FrameMsg| {
        let close = matches!(message, FrameMsg::Close);
        button(container(glyph(shape, 10.0, p.frame_text)).center(Length::Fill))
            .width(BUTTON)
            .height(Length::Fill)
            .padding(0)
            .style(move |_, status| {
                let hover = matches!(status, button::Status::Hovered | button::Status::Pressed);
                let ground = if close { Color::from_rgb8(0xe8, 0x11, 0x23) } else { Color { a: 0.08, ..p.frame_bright } };
                button::Style { background: hover.then(|| ground.into()), text_color: p.frame_text, ..Default::default() }
            })
            .on_press(Message::Frame(id, message))
    };
    row![
        one(&glyphs::MINIMIZE, FrameMsg::Minimize),
        one(if maximized { &glyphs::RESTORE } else { &glyphs::MAXIMIZE }, FrameMsg::Maximize),
        one(&glyphs::QUIT, FrameMsg::Close),
    ]
    .height(Length::Fill)
    .into()
}

/// Strips along the edges that resize a window without a system frame.
pub fn edges<'a>(id: window::Id) -> Element<'a, Message> {
    let grip = |width: Length, height: Length, direction: Direction, look: mouse::Interaction| {
        mouse_area(Space::new().width(width).height(height)).interaction(look).on_press(Message::Frame(id, FrameMsg::Resize(direction)))
    };
    use mouse::Interaction as I;
    let (edge, corner) = (Length::Fixed(EDGE), Length::Fixed(CORNER));
    let strip = |left: Direction, middle: Direction, right: Direction, a: I, b: I| {
        row![grip(corner, edge, left, a), grip(Length::Fill, edge, middle, I::ResizingVertically), grip(corner, edge, right, b)]
    };
    column![
        strip(Direction::NorthWest, Direction::North, Direction::NorthEast, I::ResizingDiagonallyDown, I::ResizingDiagonallyUp),
        row![
            grip(edge, Length::Fill, Direction::West, I::ResizingHorizontally),
            Space::new().width(Length::Fill),
            grip(edge, Length::Fill, Direction::East, I::ResizingHorizontally),
        ]
        .height(Length::Fill),
        strip(Direction::SouthWest, Direction::South, Direction::SouthEast, I::ResizingDiagonallyUp, I::ResizingDiagonallyDown),
    ]
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_second_quick_press_maximizes_and_a_third_moves_again() {
        let (mut frame, start) = (Frame::default(), Instant::now());
        assert!(!frame.press(start));
        assert!(frame.press(start + Duration::from_millis(200)));
        assert!(!frame.press(start + Duration::from_millis(400)));
        assert!(!frame.press(start + Duration::from_millis(1400)), "two slow presses only move");
    }

    #[test]
    fn the_window_has_the_icon_and_no_system_frame() {
        let settings = settings(true, true);
        assert!(settings.icon.is_some() && !settings.decorations && settings.maximized);
    }
}
