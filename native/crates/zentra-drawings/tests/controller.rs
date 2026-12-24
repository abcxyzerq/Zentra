//! One test per pointer and key rule.
mod common;

use common::*;
use zentra_core::PriceScaleMode;
use zentra_drawings::{Anchor, Controller, Cursor, Input, Key, Magnet, Mode, Mods, Pt};

const NONE: Mods = Mods { shift: false, ctrl: false, alt: false };
const SHIFT: Mods = Mods { shift: true, ctrl: false, alt: false };
const CTRL: Mods = Mods { shift: false, ctrl: true, alt: false };

struct T {
    e: zentra_core::ChartEngine,
    c: Controller,
    clock: u64,
}

fn p(x: f64, y: f64) -> Pt {
    Pt { x, y }
}

impl T {
    fn new() -> T {
        T { e: engine(), c: Controller::default(), clock: 0 }
    }
    fn send(&mut self, i: Input) -> bool {
        let e = &self.e;
        self.c.handle(&chart(e), i).used
    }
    fn down_with(&mut self, pos: Pt, mods: Mods) -> bool {
        self.clock += 1000;
        let at_ms = self.clock;
        self.send(Input::Down { pos, mods, at_ms })
    }
    fn down(&mut self, pos: Pt) -> bool {
        self.down_with(pos, NONE)
    }
    fn up(&mut self, pos: Pt) {
        self.send(Input::Up { pos, mods: NONE });
    }
    fn click(&mut self, pos: Pt) {
        self.down(pos);
        self.up(pos);
    }
    fn hover(&mut self, pos: Pt) {
        self.send(Input::Move { pos, mods: NONE, pressed: false });
    }
    fn drag(&mut self, from: Pt, to: Pt, mods: Mods) {
        self.down_with(from, mods);
        self.send(Input::Move { pos: to, mods, pressed: true });
        self.send(Input::Up { pos: to, mods });
    }
    fn key(&mut self, k: Key) {
        let e = &self.e;
        self.c.key(&chart(e), k);
    }
    fn count(&self) -> usize {
        self.c.manager.all().len()
    }
    fn points(&self, i: usize) -> Vec<Pt> {
        let d = &self.c.manager.all()[i];
        let v = view(&self.e);
        d.anchors.iter().map(|a| v.point(*a)).collect()
    }
    fn place(&mut self, tool: &str, at: &[Pt]) {
        self.c.set_tool(Some(tool));
        for &pos in at {
            self.click(pos);
        }
    }
    /// A selected-nothing trend line from (100,300) to (300,200).
    fn line() -> T {
        let mut t = T::new();
        t.place("trendline", &[p(100.0, 300.0), p(300.0, 200.0)]);
        t.c.manager.select(None);
        t
    }
}

/// The same height, and the nearest bar across: points stand on bars, 9 px apart.
fn close(a: Pt, b: Pt) -> bool {
    (a.x - b.x).abs() < 4.6 && (a.y - b.y).abs() < 0.6
}

#[test]
fn clicks_add_points_then_select_and_release_the_tool() {
    let mut t = T::new();
    t.c.set_tool(Some("trendline"));
    t.click(p(100.0, 300.0));
    t.hover(p(200.0, 250.0));
    let draft = t.c.draft().unwrap();
    assert_eq!(draft.anchors.len(), 2, "next point follows the pointer");
    t.click(p(300.0, 200.0));
    assert_eq!(t.count(), 1);
    assert!(t.c.manager.selected().is_some());
    assert_eq!(t.c.manager.tool(), None);
    assert!(close(t.points(0)[1], p(300.0, 200.0)));
}

#[test]
fn keep_drawing_keeps_the_tool() {
    let mut t = T::new();
    t.c.manager.settings.keep_drawing = true;
    t.place("hline", &[p(100.0, 100.0), p(100.0, 200.0)]);
    assert_eq!(t.count(), 2);
    assert_eq!(t.c.manager.tool(), Some("hline"));
}

#[test]
fn rect_ellipse_circle_take_press_drag_release_or_two_clicks() {
    for id in ["rect", "ellipse", "circle"] {
        let mut t = T::new();
        t.c.set_tool(Some(id));
        t.drag(p(100.0, 100.0), p(200.0, 180.0), NONE);
        assert_eq!(t.count(), 1, "{id} by drag");
        t.place(id, &[p(300.0, 100.0), p(400.0, 180.0)]);
        assert_eq!(t.count(), 2, "{id} by clicks");
    }
    let mut t = T::new();
    t.c.set_tool(Some("trendline"));
    t.drag(p(100.0, 100.0), p(200.0, 180.0), NONE);
    assert_eq!(t.count(), 0, "a line needs two clicks");
}

#[test]
fn brush_records_while_the_button_is_down_with_spacing() {
    for id in ["brush", "highlighter"] {
        let mut t = T::new();
        t.c.set_tool(Some(id));
        t.down(p(100.0, 100.0));
        for x in [101.0, 102.0, 104.0, 105.0, 110.0] {
            t.send(Input::Move { pos: p(x, 100.0), mods: NONE, pressed: true });
        }
        t.up(p(110.0, 100.0));
        assert_eq!(t.c.manager.all()[0].anchors.len(), 3, "{id}: 100, 104, 110");
    }
}

#[test]
fn polyline_ends_with_double_click_or_enter() {
    let mut t = T::new();
    t.place("polyline", &[p(100.0, 100.0), p(200.0, 150.0)]);
    t.click(p(300.0, 100.0));
    t.send(Input::Down { pos: p(300.0, 100.0), mods: NONE, at_ms: t.clock + 100 });
    assert_eq!(t.count(), 1);
    assert_eq!(t.c.manager.all()[0].anchors.len(), 3, "double click adds one point");

    let mut t = T::new();
    t.place("polyline", &[p(100.0, 100.0), p(200.0, 150.0)]);
    t.key(Key::Enter);
    assert_eq!(t.c.manager.all()[0].anchors.len(), 2);
}

#[test]
fn every_point_goes_into_the_pane_of_the_first_click() {
    let mut t = T::new();
    let mut c = chart(&t.e);
    c.panes[0].rect.h = 400.0;
    c.panes.push(zentra_drawings::PaneRect { id: "rsi".into(), rect: zentra_drawings::Rect { x: 0.0, y: 404.0, w: 800.0, h: 196.0 } });
    t.c.set_tool(Some("trendline"));
    t.c.handle(&c, Input::Down { pos: p(100.0, 450.0), mods: NONE, at_ms: 1 });
    t.c.handle(&c, Input::Down { pos: p(200.0, 100.0), mods: NONE, at_ms: 1000 });
    assert_eq!(t.c.manager.all()[0].pane_id, "rsi");
}

#[test]
fn handles_of_the_selection_win_then_bodies_top_to_bottom() {
    let mut t = T::line();
    t.place("trendline", &[p(100.0, 300.0), p(300.0, 200.0)]);
    let top = t.c.manager.all()[1].id.clone();
    t.c.manager.select(None);
    let e = engine();
    assert_eq!(t.c.hit(&chart(&e), p(200.0, 250.0)), Some((top, None)), "topmost body within 3 px");
    assert_eq!(t.c.hit(&chart(&e), p(200.0, 270.0)), None);
    let bottom = t.c.manager.all()[0].id.clone();
    t.c.manager.select(Some(&bottom));
    assert_eq!(t.c.hit(&chart(&e), p(104.0, 304.0)), Some((bottom, Some(0))), "handle radius 8");
}

#[test]
fn hidden_drawings_are_not_hittable() {
    let mut t = T::line();
    let id = t.c.manager.all()[0].id.clone();
    t.c.manager.edit(&id, |d| d.visible = false);
    assert!(!t.down(p(200.0, 250.0)));
}

#[test]
fn a_drag_starts_after_three_pixels() {
    let mut t = T::line();
    let before = t.c.manager.all()[0].anchors.clone();
    t.drag(p(200.0, 250.0), p(202.0, 250.0), NONE);
    assert_eq!(t.c.manager.all()[0].anchors, before);
    assert!(t.c.manager.selected().is_some(), "that was a click");
    t.c.manager.select(None);
    t.drag(p(200.0, 250.0), p(230.0, 260.0), NONE);
    assert_ne!(t.c.manager.all()[0].anchors, before);
    assert!(t.c.manager.selected().is_none(), "a drag selects nothing");
}

#[test]
fn a_click_on_empty_space_clears_the_selection() {
    let mut t = T::line();
    t.click(p(200.0, 250.0));
    assert!(t.c.manager.selected().is_some());
    assert!(!t.down(p(600.0, 500.0)), "the chart still gets the press");
    t.up(p(640.0, 500.0));
    assert!(t.c.manager.selected().is_some(), "that was a pan");
    t.click(p(600.0, 500.0));
    assert!(t.c.manager.selected().is_none());
}

#[test]
fn a_body_drag_keeps_the_screen_shape_also_on_a_log_scale() {
    let mut t = T::new();
    t.e.price_scale_mut("main").mode = zentra_core::PriceScaleMode::Logarithmic;
    t.place("trendline", &[p(100.0, 300.0), p(300.0, 200.0)]);
    t.drag(p(200.0, 250.0), p(240.0, 370.0), NONE);
    let pts = t.points(0);
    assert!(close(pts[0], p(134.0, 420.0)) && close(pts[1], p(332.0, 320.0)), "{pts:?}");
}

#[test]
fn a_ctrl_drag_moves_a_copy_in_one_step() {
    let mut t = T::line();
    let before = t.c.manager.all()[0].anchors.clone();
    t.drag(p(200.0, 250.0), p(200.0, 350.0), CTRL);
    assert_eq!(t.count(), 2);
    assert_eq!(t.c.manager.all()[0].anchors, before);
    t.key(Key::Undo);
    assert_eq!(t.count(), 1);
}

#[test]
fn a_highlighter_stroke_moves_whole_and_has_no_handles() {
    let mut t = T::new();
    t.c.set_tool(Some("highlighter"));
    t.down(p(100.0, 100.0));
    t.send(Input::Move { pos: p(200.0, 100.0), mods: NONE, pressed: true });
    t.up(p(200.0, 100.0));
    let e = engine();
    assert!(t.c.handles(&chart(&e), &t.c.manager.all()[0]).is_empty());
    t.drag(p(100.0, 100.0), p(100.0, 150.0), NONE);
    let pts = t.points(0);
    assert!(close(pts[0], p(100.0, 150.0)) && close(pts[1], p(200.0, 150.0)));
}

#[test]
fn locked_drawings_select_but_let_the_chart_pan() {
    let mut t = T::line();
    let id = t.c.manager.all()[0].id.clone();
    t.c.manager.edit(&id, |d| d.locked = true);
    let before = t.c.manager.all()[0].anchors.clone();
    assert!(!t.down(p(200.0, 250.0)));
    t.send(Input::Move { pos: p(250.0, 300.0), mods: NONE, pressed: true });
    t.up(p(250.0, 300.0));
    assert!(t.c.manager.selected().is_none(), "that was a pan");
    assert_eq!(t.c.manager.all()[0].anchors, before);
    t.click(p(200.0, 250.0));
    assert!(t.c.manager.selected().is_some());
}

#[test]
fn position_entry_moves_alone_and_stop_and_target_stay_on_their_side() {
    let mut t = T::new();
    t.place("position", &[p(300.0, 300.0)]);
    let a = t.c.manager.all()[0].anchors.clone();
    assert_eq!(a.len(), 3);
    assert!(a[1].price < a[0].price && a[2].price > a[0].price);
    let pts = t.points(0);
    t.drag(pts[0], p(pts[0].x, pts[0].y - 4.0), NONE);
    let b = t.c.manager.all()[0].anchors.clone();
    assert!(b[0].price > a[0].price);
    assert_eq!((b[1].price, b[2].price), (a[1].price, a[2].price));
    let pts = t.points(0);
    t.drag(pts[1], p(pts[1].x, 0.0), NONE);
    let c = t.c.manager.all()[0].anchors.clone();
    assert!(c[1].price < c[0].price, "stop cannot cross the entry");
    let pts = t.points(0);
    t.drag(pts[2], p(pts[2].x, 599.0), NONE);
    let d = t.c.manager.all()[0].anchors.clone();
    assert!(d[2].price > d[0].price, "target cannot cross the entry");
}

#[test]
fn short_position_has_the_stop_above() {
    let mut t = T::new();
    t.place("shortposition", &[p(300.0, 300.0)]);
    let a = &t.c.manager.all()[0].anchors;
    assert!(a[1].price > a[0].price && a[2].price < a[0].price);
}

#[test]
fn magnet_snaps_to_ohlc_and_ctrl_makes_it_strong() {
    let mut t = T::new();
    let near = {
        let v = view(&t.e);
        let b = v.bars[180];
        Pt { x: v.x_of_index(180.0) + 1.0, y: v.y(b.high) - 5.0 }
    };
    let high = t.e.display_bars_ref()[180].high;
    for (magnet, mods, snaps) in [
        (Magnet::Weak, NONE, true),
        (Magnet::Strong, NONE, true),
        (Magnet::Off, NONE, false),
        (Magnet::Off, CTRL, true),
        (Magnet::Strong, CTRL, true),
    ] {
        t.c.manager.settings.magnet = magnet;
        t.c.set_tool(Some("hline"));
        t.down_with(near, mods);
        let got = t.c.manager.selected().unwrap().anchors[0].price;
        assert_eq!(got == high, snaps, "{magnet:?} {mods:?}");
    }
}

#[test]
fn weak_magnet_ignores_far_points() {
    let mut t = T::new();
    t.c.manager.settings.magnet = Magnet::Weak;
    t.place("hline", &[p(400.0, 20.0)]);
    let v = view(&t.e);
    assert!((v.y(t.c.manager.all()[0].anchors[0].price) - 20.0).abs() < 0.6);
}

#[test]
fn shift_snaps_to_45_degrees_and_skips_the_magnet() {
    let mut t = T::new();
    t.c.manager.settings.magnet = Magnet::Strong;
    t.c.set_tool(Some("trendline"));
    t.click(p(200.0, 300.0));
    t.down_with(p(300.0, 310.0), SHIFT);
    let pts = t.points(0);
    assert!((pts[1].y - pts[0].y).abs() < 0.01, "{pts:?}");
}

#[test]
fn escape_cancels_then_releases_the_tool_then_clears_the_selection() {
    let mut t = T::line();
    let before = t.c.manager.all()[0].anchors.clone();
    t.down(p(200.0, 250.0));
    t.send(Input::Move { pos: p(200.0, 350.0), mods: NONE, pressed: true });
    t.key(Key::Escape);
    assert_eq!(t.c.manager.all()[0].anchors, before, "drag restored");
    t.up(p(200.0, 350.0));
    t.click(p(200.0, 250.0));
    assert!(t.c.manager.selected().is_some());

    t.c.set_tool(Some("trendline"));
    t.click(p(50.0, 50.0));
    t.key(Key::Escape);
    assert!(t.c.draft().is_none());
    assert_eq!(t.c.manager.tool(), Some("trendline"));
    t.key(Key::Escape);
    assert_eq!(t.c.manager.tool(), None);
    t.key(Key::Escape);
    assert!(t.c.manager.selected().is_none());
}

#[test]
fn delete_spares_a_locked_drawing_among_several_and_takes_the_hovered_one() {
    let mut t = two();
    let ids: Vec<String> = t.c.manager.all().iter().map(|d| d.id.clone()).collect();
    t.c.manager.edit(&ids[0], |d| d.locked = true);
    t.c.manager.select_all(&ids);
    t.key(Key::Delete);
    assert_eq!(t.count(), 1);
    t.c.manager.select(None);
    t.hover(p(600.0, 50.0));
    t.key(Key::Delete);
    assert_eq!(t.count(), 1);
    t.hover(p(200.0, 250.0));
    t.key(Key::Delete);
    assert_eq!(t.count(), 0);
}

#[test]
fn undo_and_redo_keys() {
    let mut t = T::line();
    t.key(Key::Undo);
    assert_eq!(t.count(), 0);
    t.key(Key::Redo);
    assert_eq!(t.count(), 1);
}

#[test]
fn duplicate_lands_on_its_source() {
    let mut t = T::line();
    let id = t.c.manager.all()[0].id.clone();
    t.c.manager.select(Some(&id));
    t.key(Key::Duplicate);
    assert!(close(t.points(1)[0], p(100.0, 300.0)));
}

#[test]
fn arrows_move_by_bars_and_ticks() {
    let mut t = T::line();
    let id = t.c.manager.all()[0].id.clone();
    t.c.manager.select(Some(&id));
    let a = t.c.manager.all()[0].anchors[0];
    t.key(Key::Arrow(1, 0));
    t.key(Key::Arrow(0, 10));
    let b = t.c.manager.all()[0].anchors[0];
    let tick = view(&t.e).tick;
    assert_eq!(b.time_ms - a.time_ms, 3_600_000);
    assert!((b.price - a.price - 10.0 * tick).abs() < 1e-9, "{a:?} {b:?}");
}

#[test]
fn tool_keys_select_the_tool() {
    let mut t = T::new();
    t.key(Key::Tool("vline"));
    assert_eq!(t.c.manager.tool(), Some("vline"));
}

#[test]
fn a_drag_with_a_lost_release_ends_on_the_next_unpressed_move() {
    let mut t = T::line();
    t.down(p(200.0, 250.0));
    t.send(Input::Move { pos: p(200.0, -50.0), mods: NONE, pressed: true });
    let moved = t.c.manager.all()[0].anchors.clone();
    t.hover(p(400.0, 400.0));
    t.hover(p(500.0, 400.0));
    assert_eq!(t.c.manager.all()[0].anchors, moved);
    assert!(t.c.dragged_id().is_none());
    t.key(Key::Undo);
    assert_ne!(t.c.manager.all()[0].anchors, moved);
}

#[test]
fn cursor_shows_cross_hand_and_move() {
    let mut t = T::line();
    t.hover(p(200.0, 250.0));
    assert_eq!(t.c.cursor(), Cursor::Hand);
    t.click(p(200.0, 250.0));
    t.hover(p(100.0, 300.0));
    assert_eq!(t.c.cursor(), Cursor::Default);
    t.c.set_tool(Some("ray"));
    assert_eq!(t.c.cursor(), Cursor::Cross);
}

#[test]
fn text_tools_open_the_editor_and_an_empty_new_text_leaves_nothing() {
    let mut t = T::new();
    t.place("text", &[p(100.0, 100.0)]);
    let r = t.c.take_edit_request().unwrap();
    assert!(r.new);
    t.c.commit_text(&r, "  ");
    assert_eq!(t.count(), 0);
    assert!(!t.c.manager.can_undo(), "no undo step");

    t.place("text", &[p(100.0, 100.0)]);
    let r = t.c.take_edit_request().unwrap();
    t.c.commit_text(&r, "hi\nthere");
    t.click(p(105.0, 105.0));
    t.send(Input::Down { pos: p(105.0, 105.0), mods: NONE, at_ms: t.clock + 100 });
    let r = t.c.take_edit_request().unwrap();
    assert!(!r.new);
}

/// Places a drawing by two clicks and leaves it selected.
fn placed(t: &mut T, tool: &'static str, a: Pt, b: Pt) -> String {
    t.c.set_tool(Some(tool));
    t.click(a);
    t.click(b);
    let id = t.c.manager.all().last().unwrap().id.clone();
    t.c.manager.select(Some(&id));
    id
}

#[test]
fn a_handle_shows_the_way_it_sizes() {
    let mut t = T::new();
    let (a, b) = (Pt { x: 100.0, y: 400.0 }, Pt { x: 300.0, y: 200.0 });
    placed(&mut t, "rect", a, b);
    // Screen y grows downward: the second corner is top right.
    t.hover(a);
    assert_eq!(t.c.cursor(), Cursor::ResizeUp);
    let mut t = T::new();
    placed(&mut t, "ray", Pt { x: 100.0, y: 300.0 }, Pt { x: 400.0, y: 300.0 });
    t.hover(Pt { x: 400.0, y: 300.0 });
    assert_eq!(t.c.cursor(), Cursor::ResizeX);
}

#[test]
fn escape_keeps_a_polyline_of_two_points() {
    let mut t = T::new();
    t.place("polyline", &[p(100.0, 300.0), p(200.0, 200.0)]);
    t.key(Key::Escape);
    assert!(t.c.draft().is_none() && t.count() == 1);
}

/// Two lines, the second 200 px under the first, none selected.
fn two() -> T {
    let mut t = T::line();
    t.place("trendline", &[p(100.0, 500.0), p(300.0, 400.0)]);
    t.c.manager.select(None);
    t
}

#[test]
fn shift_or_ctrl_click_builds_a_selection_that_copies_as_one() {
    let mut t = two();
    t.click(p(200.0, 250.0));
    t.drag(p(200.0, 450.0), p(200.0, 450.0), SHIFT);
    assert_eq!(t.c.manager.selected_ids().len(), 2);
    t.drag(p(200.0, 450.0), p(200.0, 450.0), CTRL);
    assert_eq!(t.c.manager.selected_ids().len(), 1);
    t.drag(p(200.0, 450.0), p(200.0, 450.0), CTRL);
    t.drag(p(200.0, 250.0), p(400.0, 250.0), CTRL);
    assert_eq!((t.count(), t.c.manager.selected_ids().len()), (4, 2));
    assert!(close(t.points(0)[0], p(100.0, 300.0)) && close(t.points(2)[0], p(300.0, 300.0)));
    t.key(Key::Undo);
    assert_eq!(t.count(), 2);
}

#[test]
fn ctrl_drag_on_an_empty_spot_selects_what_the_box_touches() {
    let mut t = two();
    assert!(t.c.would_use(&chart(&t.e), p(50.0, 180.0), CTRL), "the chart does not pan");
    t.drag(p(50.0, 180.0), p(150.0, 320.0), CTRL);
    assert_eq!(t.c.manager.selected_ids().len(), 1);
    t.drag(p(50.0, 480.0), p(150.0, 520.0), CTRL);
    assert_eq!(t.c.manager.selected_ids().len(), 2, "boxes add up");
}

#[test]
fn the_middle_button_deletes_under_it_but_nothing_locked() {
    let mut t = two();
    let ids: Vec<String> = t.c.manager.all().iter().map(|d| d.id.clone()).collect();
    t.c.manager.edit(&ids[0], |d| d.locked = true);
    t.send(Input::Erase { pos: p(200.0, 250.0) });
    assert_eq!(t.count(), 2);
    t.send(Input::Erase { pos: p(200.0, 450.0) });
    assert_eq!(t.count(), 1);
}

#[test]
fn the_eraser_wipes_what_it_is_dragged_over_in_one_step() {
    let mut t = two();
    t.c.set_mode(Mode::Eraser);
    t.drag(p(200.0, 250.0), p(200.0, 450.0), NONE);
    assert_eq!(t.count(), 0);
    t.key(Key::Undo);
    assert_eq!(t.count(), 2);
    t.send(Input::Cancel);
    assert_eq!(t.c.mode(), Mode::Pointer);
}

#[test]
fn the_ruler_measures_and_is_gone_with_the_next_press() {
    let mut t = T::new();
    t.drag(p(100.0, 100.0), p(100.0, 100.0), SHIFT);
    t.hover(p(300.0, 200.0));
    let v = view(&t.e);
    let end = v.point(t.c.ruler().unwrap().2);
    assert!(close(end, p(300.0, 200.0)));
    t.click(p(300.0, 200.0));
    t.hover(p(500.0, 300.0));
    let v = view(&t.e);
    assert!(close(v.point(t.c.ruler().unwrap().2), p(300.0, 200.0)), "it stays where it was put");
    t.down(p(600.0, 100.0));
    assert!(t.c.ruler().is_none() && t.count() == 0);
    // In one drag, from the toolbar's mode.
    t.c.set_mode(Mode::Measure);
    t.drag(p(100.0, 100.0), p(200.0, 150.0), NONE);
    assert!(t.c.ruler().is_some() && !t.c.busy());
}

#[test]
fn a_hovered_drawing_can_be_taken_by_its_handle() {
    let mut t = T::line();
    t.hover(p(200.0, 250.0));
    t.hover(p(103.0, 298.0));
    t.drag(p(100.0, 300.0), p(100.0, 400.0), NONE);
    assert!(close(t.points(0)[0], p(100.0, 400.0)) && close(t.points(0)[1], p(300.0, 200.0)));
}

#[test]
fn a_right_press_selects_the_drawing_under_it() {
    let mut t = T::new();
    let id = placed(&mut t, "trendline", Pt { x: 100.0, y: 300.0 }, Pt { x: 400.0, y: 300.0 });
    t.c.manager.select(None);
    t.c.select_under(&chart(&t.e), Pt { x: 250.0, y: 301.0 });
    assert_eq!(t.c.manager.selected_id(), Some(id.as_str()));
}

#[test]
fn a_drag_on_a_locked_drawing_is_left_to_the_chart() {
    let mut t = T::new();
    let id = placed(&mut t, "trendline", Pt { x: 100.0, y: 300.0 }, Pt { x: 400.0, y: 300.0 });
    t.c.manager.edit(&id, |d| d.locked = true);
    let before = t.c.manager.all()[0].anchors.clone();
    let from = Pt { x: 250.0, y: 300.0 };
    assert!(!t.c.would_use(&chart(&t.e), from, NONE));
    assert!(!t.down(from));
    assert!(!t.send(Input::Move { pos: Pt { x: 300.0, y: 350.0 }, mods: NONE, pressed: true }));
    assert_eq!(t.c.manager.all()[0].anchors, before);
}

#[test]
fn a_body_drag_moves_every_point_by_the_same_pixels() {
    for log in [false, true] {
        let mut t = T::new();
        // A weekend: the bars after the hundredth come two days later.
        let mut data = bars(200);
        data.iter_mut().skip(150).for_each(|b| b.time_ms += 48 * HOUR);
        t.e = engine_with(data);
        if log {
            t.e.price_scale_mut("main").mode = PriceScaleMode::Logarithmic;
        }
        let (a, b) = {
            let v = view(&t.e);
            (v.point(Anchor { time_ms: T0 + 130 * HOUR, price: 90.0 }), v.point(Anchor { time_ms: T0 + 228 * HOUR, price: 115.0 }))
        };
        placed(&mut t, "trendline", a, b);
        let before: Vec<Pt> = t.c.manager.all()[0].anchors.iter().map(|p| view(&t.e).point(*p)).collect();
        let grab = a.mid(b);
        let by = Pt { x: 36.0, y: -40.0 };
        t.drag(grab, grab.add(by), NONE);
        for (p, old) in t.c.manager.all()[0].anchors.iter().zip(before) {
            let now = view(&t.e).point(*p);
            assert!(now.dist(old.add(by)) < 1.0, "log {log}: {old:?} -> {now:?}");
        }
    }
}

#[test]
fn the_second_line_of_a_parallel_channel_goes_through_the_pointer() {
    let mut t = T::new();
    t.place("parallel-channel", &[p(100.0, 300.0), p(300.0, 200.0), p(300.0, 260.0)]);
    // Kept 60 px under the middle of the first line.
    assert!((t.points(0)[2].y - 310.0).abs() < 0.6, "{:?}", t.points(0));
}

/// A trend line with words over its middle, and the middle of those words.
fn worded() -> (T, String, Pt) {
    let mut t = T::line();
    let id = t.c.manager.all()[0].id.clone();
    t.c.manager.edit(&id, |d| d.style.text = Some("liquidity".into()));
    // 6 px off the middle of the line, and half a line of text more.
    (t, id, p(192.0, 234.0))
}

#[test]
fn a_click_on_words_opens_them_and_a_drag_does_not() {
    let (mut t, id, at) = worded();
    t.hover(at);
    assert_eq!(t.c.cursor(), Cursor::Text);
    // The line is 3 px wide to the pointer: the words are the chart's to pan from.
    assert!(!t.down(at));
    t.up(at);
    assert_eq!(t.c.take_edit_request().map(|r| (r.id, r.new)), Some((id.clone(), false)));
    assert_eq!(t.c.manager.selected_id(), Some(id.as_str()));
    let before = t.points(0);
    t.drag(at, at.add(p(40.0, 0.0)), NONE);
    assert!(t.c.take_edit_request().is_none());
    assert_eq!(t.points(0), before);
    // Beside the words is the line, which a click selects and a drag moves.
    let beside = p(118.0, 291.0);
    t.hover(beside);
    assert_eq!(t.c.cursor(), Cursor::Hand);
    t.click(beside);
    assert!(t.c.take_edit_request().is_none());
    t.drag(beside, beside.add(p(0.0, 30.0)), NONE);
    assert!(t.c.take_edit_request().is_none());
    assert_ne!(t.points(0), before);
}

#[test]
fn handles_locks_and_drawings_above_win_over_words() {
    // Words on the line itself lie under its middle handle once it is selected.
    let (mut t, id, _) = worded();
    t.c.manager.edit(&id, |d| {
        d.style.extra.insert("vAlign".into(), "center".into());
        d.style.middle_point = Some(true);
    });
    let middle = p(200.0, 250.0);
    t.click(middle);
    assert!(t.c.take_edit_request().is_some());
    let handles = t.c.handles(&chart(&t.e), t.c.manager.selected().unwrap());
    t.click(handles[2]);
    assert!(t.c.take_edit_request().is_none(), "the handle has the press");

    let (mut t, id, at) = worded();
    t.c.manager.edit(&id, |d| d.locked = true);
    t.click(at);
    assert!(t.c.take_edit_request().is_none());

    let (mut t, _, at) = worded();
    t.place("trendline", &[at.add(p(-50.0, 0.0)), at.add(p(50.0, 0.0))]);
    t.c.manager.select(None);
    t.click(at.add(p(-20.0, 0.0)));
    assert!(t.c.take_edit_request().is_none());
}

/// A text moves by its letters and opens by a click on them.
#[test]
fn a_text_still_moves_by_its_letters() {
    let mut t = T::new();
    t.place("text", &[p(100.0, 100.0)]);
    let request = t.c.take_edit_request().expect("typed at once");
    t.c.commit_text(&request, "sweep");
    t.c.manager.select(None);
    let (at, before) = (p(115.0, 112.0), t.points(0));
    t.drag(at, at.add(p(45.0, 20.0)), NONE);
    assert!(t.c.take_edit_request().is_none());
    assert_ne!(t.points(0), before);
    t.click(at.add(p(45.0, 20.0)));
    assert!(t.c.take_edit_request().is_some_and(|r| !r.new));
}

#[test]
fn words_over_candles_get_a_wider_rim() {
    let e = engine();
    let v = view(&e);
    let bar = &v.bars[v.index_at_x(300.0).round() as usize];
    let (x, middle) = (v.x(bar.time_ms), v.y((bar.high + bar.low) / 2.0));
    let rim = |y: f64| {
        let mut d = zentra_drawings::Drawing::new("trendline", vec![v.anchor(p(x - 60.0, y + 14.0)), v.anchor(p(x + 60.0, y + 14.0))]);
        d.style.text = Some("sweep".into());
        let cmds = zentra_drawings::tools::commands(&d, &v, &Default::default());
        cmds.iter().find_map(|c| if let zentra_drawings::shape::Kind::Text { face, .. } = &c.kind { Some(face.halo) } else { None }).expect("words")
    };
    assert_eq!((rim(middle), rim(v.rect.y + 2.0)), (5.0, 3.0));
}
