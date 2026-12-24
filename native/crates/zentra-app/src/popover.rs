//! A trigger with something floating at it: below, or above when there is no room. A press
//! outside it or Escape closes it, and reaches nothing behind.

use iced::advanced::layout::{self, Layout};
use iced::advanced::widget::{Operation, Tree, Widget, tree};
use iced::advanced::{Clipboard, Shell, overlay, renderer};
use iced::{Element, Event, Length, Point, Rectangle, Renderer, Size, Theme, Vector, keyboard, mouse, touch};

const GAP: f32 = 4.0;
/// Where the charts start, right of the tool rail.
const RAIL: f32 = 48.0;

pub struct Popover<'a, M> {
    trigger: Element<'a, M>,
    content: Option<Element<'a, M>>,
    close: M,
    /// Lines up with the trigger's right edge, not its left.
    end: bool,
    gap: f32,
}

pub fn popover<'a, M: Clone + 'a>(trigger: impl Into<Element<'a, M>>, content: Option<Element<'a, M>>, close: M) -> Element<'a, M> {
    Element::new(Popover { trigger: trigger.into(), content, close, end: false, gap: GAP })
}

/// One of a panel over the chart: a little further off, and kept clear of the tool rail.
pub fn popover_far<'a, M: Clone + 'a>(trigger: impl Into<Element<'a, M>>, content: Option<Element<'a, M>>, close: M, end: bool) -> Element<'a, M> {
    Element::new(Popover { trigger: trigger.into(), content, close, end, gap: 6.0 })
}

/// The same, lined up with the trigger's right edge.
pub fn popover_end<'a, M: Clone + 'a>(trigger: impl Into<Element<'a, M>>, content: Option<Element<'a, M>>, close: M) -> Element<'a, M> {
    Element::new(Popover { trigger: trigger.into(), content, close, end: true, gap: GAP })
}

impl<M: Clone> Widget<M, Theme, Renderer> for Popover<'_, M> {
    fn size(&self) -> Size<Length> {
        self.trigger.as_widget().size()
    }

    fn layout(&mut self, tree: &mut Tree, renderer: &Renderer, limits: &layout::Limits) -> layout::Node {
        self.trigger.as_widget_mut().layout(&mut tree.children[0], renderer, limits)
    }

    fn draw(&self, tree: &Tree, renderer: &mut Renderer, theme: &Theme, style: &renderer::Style, layout: Layout<'_>, cursor: mouse::Cursor, viewport: &Rectangle) {
        self.trigger.as_widget().draw(&tree.children[0], renderer, theme, style, layout, cursor, viewport);
    }

    fn tag(&self) -> tree::Tag {
        tree::Tag::stateless()
    }

    fn children(&self) -> Vec<Tree> {
        std::iter::once(&self.trigger).chain(&self.content).map(Tree::new).collect()
    }

    fn diff(&self, tree: &mut Tree) {
        let all: Vec<&Element<'_, M>> = std::iter::once(&self.trigger).chain(&self.content).collect();
        tree.diff_children(&all);
    }

    fn operate(&mut self, tree: &mut Tree, layout: Layout<'_>, renderer: &Renderer, operation: &mut dyn Operation) {
        self.trigger.as_widget_mut().operate(&mut tree.children[0], layout, renderer, operation);
    }

    fn update(&mut self, tree: &mut Tree, event: &Event, layout: Layout<'_>, cursor: mouse::Cursor, renderer: &Renderer, clipboard: &mut dyn Clipboard, shell: &mut Shell<'_, M>, viewport: &Rectangle) {
        self.trigger.as_widget_mut().update(&mut tree.children[0], event, layout, cursor, renderer, clipboard, shell, viewport);
    }

    fn mouse_interaction(&self, tree: &Tree, layout: Layout<'_>, cursor: mouse::Cursor, viewport: &Rectangle, renderer: &Renderer) -> mouse::Interaction {
        self.trigger.as_widget().mouse_interaction(&tree.children[0], layout, cursor, viewport, renderer)
    }

    fn overlay<'b>(&'b mut self, tree: &'b mut Tree, layout: Layout<'b>, _renderer: &Renderer, _viewport: &Rectangle, translation: Vector) -> Option<overlay::Element<'b, M, Theme, Renderer>> {
        let content = self.content.as_mut()?;
        let at = layout.bounds() + translation;
        Some(overlay::Element::new(Box::new(Floating { content, tree: &mut tree.children[1], at, close: self.close.clone(), end: self.end, gap: self.gap })))
    }
}

/// Something put over what is behind it. Unlike a pin it keeps its size where it runs past
/// the edge.
struct Placed<'a, M> {
    content: Element<'a, M>,
    spot: Spot,
}

enum Spot {
    At(Point),
    Beside(Beside),
}

pub fn placed<'a, M: 'a>(content: impl Into<Element<'a, M>>, at: Point) -> Element<'a, M> {
    Element::new(Placed { content: content.into(), spot: Spot::At(at) })
}

/// Where a panel opens: next to the bar whose button opened it.
pub struct Beside {
    /// What the panel belongs to; the place is chosen once for each.
    pub owner: String,
    pub bar: Rectangle,
    /// Tries the room above the bar first.
    pub above: bool,
    /// How far it was dragged since.
    pub moved: Vector,
}

#[derive(Default)]
struct Chosen {
    owner: String,
    left: f32,
    /// The top edge, or the bottom one of a panel that grows upwards.
    edge: f32,
    up: bool,
    most: f32,
}

impl Beside {
    /// From the bar's edge to the panel, and from the panel to the window's edge.
    const GAP: f32 = 8.0;
    const EDGE: f32 = 12.0;
    /// With less room than this on both sides the panel covers the bar.
    const LEAST: f32 = 200.0;
    /// How much of a dragged panel stays in reach.
    const HOLD: Size = Size::new(80.0, 48.0);

    fn choose(&self, panel: Size, area: Size) -> Chosen {
        let bar = self.bar;
        let above = bar.y - Self::GAP - Self::EDGE;
        let below = area.height - (bar.y + bar.height) - Self::GAP - Self::EDGE;
        let fits = |up: bool| (if up { above } else { below }) >= panel.height;
        let up = if fits(self.above) { self.above } else if fits(!self.above) { !self.above } else { above > below };
        let room = if up { above } else { below };
        let left = bar.x.min(area.width - panel.width - 4.0).max(4.0);
        let owner = self.owner.clone();
        if room < Self::LEAST {
            let edge = bar.y.min(area.height - panel.height - Self::EDGE).max(Self::EDGE);
            return Chosen { owner, left, edge, up: false, most: area.height - 2.0 * Self::EDGE };
        }
        let edge = if up { bar.y - Self::GAP } else { bar.y + bar.height + Self::GAP };
        Chosen { owner, left, edge, up, most: room }
    }
}

pub fn beside<'a, M: 'a>(content: impl Into<Element<'a, M>>, beside: Beside) -> Element<'a, M> {
    Element::new(Placed { content: content.into(), spot: Spot::Beside(beside) })
}

impl<M> Widget<M, Theme, Renderer> for Placed<'_, M> {
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }

    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<Chosen>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(Chosen::default())
    }

    fn layout(&mut self, tree: &mut Tree, renderer: &Renderer, limits: &layout::Limits) -> layout::Node {
        let area = limits.max();
        let beside = match &self.spot {
            Spot::At(at) => {
                let node = self.content.as_widget_mut().layout(&mut tree.children[0], renderer, &layout::Limits::new(Size::ZERO, area));
                return layout::Node::with_children(area, vec![node.move_to(*at)]);
            }
            Spot::Beside(beside) => beside,
        };
        let mut measure = |tree: &mut Tree, most: f32| {
            let limits = layout::Limits::new(Size::ZERO, Size::new(area.width, most.min(area.height - 2.0 * Beside::EDGE).max(0.0)));
            self.content.as_widget_mut().layout(&mut tree.children[0], renderer, &limits)
        };
        if tree.state.downcast_ref::<Chosen>().owner != beside.owner {
            let natural = measure(tree, area.height).size();
            *tree.state.downcast_mut::<Chosen>() = beside.choose(natural, area);
        }
        let most = tree.state.downcast_ref::<Chosen>().most;
        let node = measure(tree, most);
        let at = tree.state.downcast_ref::<Chosen>();
        let top = if at.up { at.edge - node.size().height } else { at.edge };
        let keep = |v: f32, from: f32, to: f32| v.min(to).max(from);
        let moved = beside.moved;
        let x = keep(at.left + moved.x, Beside::HOLD.width - node.size().width, area.width - Beside::HOLD.width);
        let y = keep(top + moved.y, 0.0, area.height - Beside::HOLD.height);
        layout::Node::with_children(area, vec![node.move_to(Point::new(x, y))])
    }

    fn draw(&self, tree: &Tree, renderer: &mut Renderer, theme: &Theme, style: &renderer::Style, layout: Layout<'_>, cursor: mouse::Cursor, viewport: &Rectangle) {
        for layout in layout.children() {
            self.content.as_widget().draw(&tree.children[0], renderer, theme, style, layout, cursor, viewport);
        }
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.content)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(&[&self.content]);
    }

    fn operate(&mut self, tree: &mut Tree, layout: Layout<'_>, renderer: &Renderer, operation: &mut dyn Operation) {
        for layout in layout.children() {
            self.content.as_widget_mut().operate(&mut tree.children[0], layout, renderer, operation);
        }
    }

    fn update(&mut self, tree: &mut Tree, event: &Event, layout: Layout<'_>, cursor: mouse::Cursor, renderer: &Renderer, clipboard: &mut dyn Clipboard, shell: &mut Shell<'_, M>, viewport: &Rectangle) {
        for layout in layout.children() {
            self.content.as_widget_mut().update(&mut tree.children[0], event, layout, cursor, renderer, clipboard, shell, viewport);
        }
    }

    fn mouse_interaction(&self, tree: &Tree, layout: Layout<'_>, cursor: mouse::Cursor, viewport: &Rectangle, renderer: &Renderer) -> mouse::Interaction {
        layout.children().next().map_or(mouse::Interaction::None, |layout| self.content.as_widget().mouse_interaction(&tree.children[0], layout, cursor, viewport, renderer))
    }

    fn overlay<'b>(&'b mut self, tree: &'b mut Tree, layout: Layout<'b>, renderer: &Renderer, viewport: &Rectangle, translation: Vector) -> Option<overlay::Element<'b, M, Theme, Renderer>> {
        let layout = layout.children().next()?;
        self.content.as_widget_mut().overlay(&mut tree.children[0], layout, renderer, viewport, translation)
    }
}

struct Floating<'a, 'b, M> {
    content: &'b mut Element<'a, M>,
    tree: &'b mut Tree,
    /// The trigger on screen.
    at: Rectangle,
    close: M,
    end: bool,
    gap: f32,
}

impl<M: Clone> overlay::Overlay<M, Theme, Renderer> for Floating<'_, '_, M> {
    fn layout(&mut self, renderer: &Renderer, bounds: Size) -> layout::Node {
        let node = self.content.as_widget_mut().layout(self.tree, renderer, &layout::Limits::new(Size::ZERO, bounds));
        let size = node.size();
        let below = self.at.y + self.at.height + self.gap;
        let y = if below + size.height <= bounds.height { below } else { (self.at.y - self.gap - size.height).max(4.0) };
        let left = if self.end { self.at.x + self.at.width - size.width } else { self.at.x };
        let least = if self.gap > GAP { RAIL } else { 4.0 };
        let x = left.min(bounds.width - size.width - 4.0).max(least);
        node.move_to(Point::new(x, y))
    }

    fn draw(&self, renderer: &mut Renderer, theme: &Theme, style: &renderer::Style, layout: Layout<'_>, cursor: mouse::Cursor) {
        self.content.as_widget().draw(self.tree, renderer, theme, style, layout, cursor, &layout.bounds());
    }

    fn operate(&mut self, layout: Layout<'_>, renderer: &Renderer, operation: &mut dyn Operation) {
        self.content.as_widget_mut().operate(self.tree, layout, renderer, operation);
    }

    fn update(&mut self, event: &Event, layout: Layout<'_>, cursor: mouse::Cursor, renderer: &Renderer, clipboard: &mut dyn Clipboard, shell: &mut Shell<'_, M>) {
        let escape = matches!(event, Event::Keyboard(keyboard::Event::KeyPressed { key: keyboard::Key::Named(keyboard::key::Named::Escape), .. }));
        let press = matches!(event, Event::Mouse(mouse::Event::ButtonPressed(_)) | Event::Touch(touch::Event::FingerPressed { .. }));
        if escape || (press && !cursor.is_over(layout.bounds())) {
            shell.publish(self.close.clone());
            shell.capture_event();
            return;
        }
        self.content.as_widget_mut().update(self.tree, event, layout, cursor, renderer, clipboard, shell, &layout.bounds());
        if press {
            shell.capture_event();
        }
    }

    fn mouse_interaction(&self, layout: Layout<'_>, cursor: mouse::Cursor, renderer: &Renderer) -> mouse::Interaction {
        if !cursor.is_over(layout.bounds()) {
            return mouse::Interaction::None;
        }
        match self.content.as_widget().mouse_interaction(self.tree, layout, cursor, &layout.bounds(), renderer) {
            mouse::Interaction::None => mouse::Interaction::Idle,
            other => other,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const AREA: Size = Size::new(1500.0, 900.0);

    fn at(y: f32, above: bool, height: f32) -> Chosen {
        let bar = Rectangle { x: 300.0, y, width: 400.0, height: 40.0 };
        Beside { owner: "a".into(), bar, above, moved: Vector::ZERO }.choose(Size::new(360.0, height), AREA)
    }

    #[test]
    fn a_panel_takes_the_first_side_with_room_for_it() {
        let c = at(200.0, false, 500.0);
        assert_eq!((c.left, c.edge, c.up, c.most), (300.0, 248.0, false, 640.0));
        // Away from the drawing, when it fits there.
        assert!(at(500.0, true, 300.0).up);
        assert!(!at(100.0, true, 300.0).up);
        // Neither side fits: the roomier one, no taller than its room.
        let c = at(500.0, false, 800.0);
        assert_eq!((c.edge, c.up, c.most), (492.0, true, 480.0));
    }

    #[test]
    fn a_short_window_puts_the_panel_over_its_bar() {
        let bar = Rectangle { x: 1400.0, y: 180.0, width: 90.0, height: 40.0 };
        let c = Beside { owner: "a".into(), bar, above: false, moved: Vector::ZERO }.choose(Size::new(360.0, 300.0), Size::new(1500.0, 400.0));
        assert_eq!((c.left, c.edge, c.up, c.most), (1136.0, 88.0, false, 376.0));
    }
}
