//! The button of the whole app. It takes the same styles as the toolkit's, and eases between them:
//! a pointer that passes over a row of buttons leaves a soft trail instead of a flicker. A press
//! shows at once.

use std::cell::Cell;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use iced::advanced::widget::{Operation, Tree, tree};
use iced::advanced::{Clipboard, Layout, Shell, Widget, layout, overlay, renderer};
use iced::{Background, Color, Element, Event, Length, Padding, Rectangle, Renderer, Shadow, Size, Theme, Vector, mouse, touch, window};
pub use iced::widget::button::{Status, Style};

use crate::state::cell::CALM;

/// The pointer comes: quick, it is an answer.
const IN: Duration = Duration::from_millis(70);
/// It goes: slower, nobody waits for it.
const OUT: Duration = Duration::from_millis(140);

pub struct Button<'a, Message> {
    content: Element<'a, Message>,
    on_press: Option<Message>,
    on_down: Option<Message>,
    shape: mouse::Interaction,
    width: Length,
    height: Length,
    padding: Padding,
    style: Box<dyn Fn(&Theme, Status) -> Style + 'a>,
}

pub fn button<'a, Message>(content: impl Into<Element<'a, Message>>) -> Button<'a, Message> {
    let content = content.into();
    let size = content.as_widget().size_hint();
    Button {
        content,
        on_press: None,
        on_down: None,
        shape: mouse::Interaction::Pointer,
        width: size.width.fluid(),
        height: size.height.fluid(),
        padding: iced::widget::button::DEFAULT_PADDING,
        style: Box::new(iced::widget::button::primary),
    }
}

impl<'a, Message> Button<'a, Message> {
    pub fn width(mut self, width: impl Into<Length>) -> Self {
        self.width = width.into();
        self
    }

    pub fn height(mut self, height: impl Into<Length>) -> Self {
        self.height = height.into();
        self
    }

    pub fn padding(mut self, padding: impl Into<Padding>) -> Self {
        self.padding = padding.into();
        self
    }

    /// Without a message the button is disabled.
    pub fn on_press(self, message: Message) -> Self {
        self.on_press_maybe(Some(message))
    }

    pub fn on_press_maybe(mut self, message: Option<Message>) -> Self {
        self.on_press = message;
        self
    }

    /// Told as soon as the button goes down, for what can be dragged.
    pub fn on_down(mut self, message: Message) -> Self {
        self.on_down = Some(message);
        self
    }

    /// The pointer over it, where that is not the usual hand.
    pub fn shape(mut self, shape: mouse::Interaction) -> Self {
        self.shape = shape;
        self
    }

    pub fn style(mut self, style: impl Fn(&Theme, Status) -> Style + 'a) -> Self {
        self.style = Box::new(style);
        self
    }
}

#[derive(Default)]
struct State {
    pressed: bool,
    /// As of the last frame.
    status: Option<Status>,
    /// The look it is leaving, and how far along it is.
    from: Option<Style>,
    since: Option<(Instant, Duration)>,
    t: f32,
    /// The look of the last frame.
    shown: Cell<Option<Style>>,
}

impl State {
    /// A frame at `now`. `true` while more of them are needed.
    fn frame(&mut self, status: Status, now: Instant) -> bool {
        if let Some(before) = self.status.replace(status).filter(|s| *s != status) {
            let time = match (before, status) {
                (Status::Active, Status::Hovered) => Some(IN),
                (_, Status::Active) => Some(OUT),
                _ => None,
            };
            self.since = time.filter(|_| !CALM.load(Ordering::Relaxed)).map(|time| (now, time));
            self.from = self.shown.get();
        }
        self.t = self.since.map_or(1.0, |(at, time)| ((now - at).as_secs_f32() / time.as_secs_f32()).min(1.0));
        if self.t >= 1.0 {
            self.since = None;
        }
        self.since.is_some()
    }

    fn look(&self, to: Style) -> Style {
        let shown = match self.from.filter(|_| self.since.is_some()) {
            // Ends gently.
            Some(from) => blend(from, to, 1.0 - (1.0 - self.t).powi(2)),
            None => to,
        };
        self.shown.set(Some(shown));
        shown
    }
}

/// A colour that is not there yet has the hue of the other one, or it would pass through grey.
fn mix(from: Color, to: Color, t: f32) -> Color {
    let from = if from.a == 0.0 { Color { a: 0.0, ..to } } else { from };
    let to = if to.a == 0.0 { Color { a: 0.0, ..from } } else { to };
    let at = |a: f32, b: f32| a + (b - a) * t;
    Color { r: at(from.r, to.r), g: at(from.g, to.g), b: at(from.b, to.b), a: at(from.a, to.a) }
}

fn blend(from: Style, to: Style, t: f32) -> Style {
    let flat = |b: Option<Background>| match b {
        None => Some(Color::TRANSPARENT),
        Some(Background::Color(c)) => Some(c),
        Some(Background::Gradient(_)) => None,
    };
    let background = match (flat(from.background), flat(to.background)) {
        (Some(a), Some(b)) => Some(mix(a, b, t)).filter(|c| c.a > 0.0).map(Background::Color),
        _ => to.background,
    };
    let mut border = to.border;
    if from.border.width == to.border.width {
        border.color = mix(from.border.color, to.border.color, t);
    }
    Style { background, text_color: mix(from.text_color, to.text_color, t), border, ..to }
}

impl<Message: Clone> Widget<Message, Theme, Renderer> for Button<'_, Message> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.content)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_ref(&self.content));
    }

    fn size(&self) -> Size<Length> {
        Size { width: self.width, height: self.height }
    }

    fn layout(&mut self, tree: &mut Tree, renderer: &Renderer, limits: &layout::Limits) -> layout::Node {
        layout::padded(limits, self.width, self.height, self.padding, |limits| self.content.as_widget_mut().layout(&mut tree.children[0], renderer, limits))
    }

    fn operate(&mut self, tree: &mut Tree, layout: Layout<'_>, renderer: &Renderer, operation: &mut dyn Operation) {
        operation.container(None, layout.bounds());
        operation.traverse(&mut |operation| {
            if let Some(inside) = layout.children().next() {
                self.content.as_widget_mut().operate(&mut tree.children[0], inside, renderer, operation);
            }
        });
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        if let Some(inside) = layout.children().next() {
            self.content.as_widget_mut().update(&mut tree.children[0], event, inside, cursor, renderer, clipboard, shell, viewport);
        }
        if shell.is_event_captured() {
            return;
        }
        let over = cursor.is_over(layout.bounds());
        let state = tree.state.downcast_mut::<State>();
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) | Event::Touch(touch::Event::FingerPressed { .. }) if self.on_press.is_some() && over => {
                state.pressed = true;
                if let Some(message) = &self.on_down {
                    shell.publish(message.clone());
                }
                shell.capture_event();
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) | Event::Touch(touch::Event::FingerLifted { .. }) if state.pressed => {
                if let Some(message) = &self.on_press {
                    state.pressed = false;
                    if over {
                        shell.publish(message.clone());
                    }
                    shell.capture_event();
                }
            }
            Event::Touch(touch::Event::FingerLost { .. }) => state.pressed = false,
            _ => {}
        }
        let status = match (&self.on_press, over) {
            (None, _) => Status::Disabled,
            (_, true) if state.pressed => Status::Pressed,
            (_, true) => Status::Hovered,
            _ => Status::Active,
        };
        if let Event::Window(window::Event::RedrawRequested(now)) = event {
            if state.frame(status, *now) {
                shell.request_redraw();
            }
        } else if state.status.is_some_and(|s| s != status) {
            shell.request_redraw();
        }
    }

    fn draw(&self, tree: &Tree, renderer: &mut Renderer, theme: &Theme, _style: &renderer::Style, layout: Layout<'_>, cursor: mouse::Cursor, viewport: &Rectangle) {
        use iced::advanced::Renderer as _;
        let state = tree.state.downcast_ref::<State>();
        let style = state.look((self.style)(theme, state.status.unwrap_or(Status::Disabled)));
        if style.background.is_some() || style.border.width > 0.0 || style.shadow.color.a > 0.0 {
            renderer.fill_quad(
                renderer::Quad { bounds: layout.bounds(), border: style.border, shadow: Shadow { ..style.shadow }, snap: style.snap },
                style.background.unwrap_or(Background::Color(Color::TRANSPARENT)),
            );
        }
        if let Some(inside) = layout.children().next() {
            self.content.as_widget().draw(&tree.children[0], renderer, theme, &renderer::Style { text_color: style.text_color }, inside, cursor, viewport);
        }
    }

    fn mouse_interaction(&self, _tree: &Tree, layout: Layout<'_>, cursor: mouse::Cursor, _viewport: &Rectangle, _renderer: &Renderer) -> mouse::Interaction {
        if self.on_press.is_some() && cursor.is_over(layout.bounds()) { self.shape } else { mouse::Interaction::default() }
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, Theme, Renderer>> {
        self.content.as_widget_mut().overlay(&mut tree.children[0], layout.children().next()?, renderer, viewport, translation)
    }
}

impl<'a, Message: Clone + 'a> From<Button<'a, Message>> for Element<'a, Message> {
    fn from(button: Button<'a, Message>) -> Self {
        Self::new(button)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hover_eases_a_press_is_at_once_and_frames_stop() {
        let style = |status| Style { background: (status != Status::Active).then(|| Color { a: 0.1, ..Color::WHITE }.into()), ..Default::default() };
        let alpha = |s: Style| match s.background {
            Some(Background::Color(c)) => c.a,
            _ => 0.0,
        };
        let (mut state, start) = (State::default(), Instant::now());
        let at = |ms| start + Duration::from_millis(ms);
        assert!(!state.frame(Status::Active, start), "nothing moves at first");
        state.look(style(Status::Active));
        assert!(state.frame(Status::Hovered, at(100)));
        state.look(style(Status::Hovered));
        assert!(state.frame(Status::Hovered, at(130)));
        let half = alpha(state.look(style(Status::Hovered)));
        assert!(half > 0.02 && half < 0.1, "{half}");
        // Leaving half way goes back from there.
        assert!(state.frame(Status::Active, at(131)));
        assert!((alpha(state.look(style(Status::Active))) - half).abs() < 0.001);
        assert!(!state.frame(Status::Active, at(400)));
        assert_eq!(alpha(state.look(style(Status::Active))), 0.0);
        assert!(!state.frame(Status::Pressed, at(500)));
        assert_eq!(alpha(state.look(style(Status::Pressed))), 0.1);
    }
}
