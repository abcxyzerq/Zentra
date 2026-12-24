mod common;

use common::*;
use serde_json::{Value, json};
use zentra_drawings::{Drawing, DrawingStyle, Manager};

fn add(m: &mut Manager, tool: &str) -> String {
    let n = zentra_drawings::tool(tool).map_or(2, |t| t.min_anchors());
    let anchors = (0..n).map(|i| at(30 - i as i64 * 5, 100.0 + i as f64)).collect();
    m.add(Drawing::new(tool, anchors), None).unwrap()
}

#[test]
fn unknown_fields_bad_entries_and_unknown_tools_survive() {
    let doc = json!({ "version": 1, "drawings": [
        { "id": "dw-3", "type": "trendline", "anchors": [{ "time": 1, "price": 2.0 }, { "time": 3, "price": 4.0 }],
          "style": { "color": "#ff0000", "futureStyle": 7 }, "futureField": "x" },
        { "id": "broken", "type": "ray" },
        { "id": "dw-4", "type": "not-yet-invented", "anchors": [{ "time": 1, "price": 2.0 }] },
    ]});
    let mut m = Manager::default();
    m.load(&doc).unwrap();
    assert_eq!(m.all().len(), 2);
    let out = m.document();
    let list = out["drawings"].as_array().unwrap();
    assert_eq!(list.len(), 3);
    assert_eq!(list[0]["futureField"], "x");
    assert_eq!(list[0]["style"]["futureStyle"], 7);
    assert_eq!(list[0]["paneId"], "main");
    assert_eq!(list[2], doc["drawings"][1], "damaged entry written back unchanged");
    assert_eq!(add(&mut m, "ray"), "dw-5");
}

#[test]
fn add_completes_or_refuses() {
    let e = engine();
    let v = view(&e);
    let mut m = Manager::default();
    assert!(m.add(Drawing::new("trendline", vec![at(1, 1.0)]), Some(&v)).is_none());
    let id = m.add(Drawing::new("position", vec![at(50, 100.0)]), Some(&v)).unwrap();
    let a = &m.get(&id).unwrap().anchors;
    assert_eq!(a.len(), 3);
    assert!(a[1].price < 100.0 && a[2].price > 100.0);
    assert!(a[1].time_ms > a[0].time_ms);
    let mut again = Drawing::new("hline", vec![at(1, 1.0)]);
    again.id = id;
    assert!(m.add(again, None).is_none(), "existing id refused");
}

#[test]
fn one_action_is_one_step_capped_at_one_hundred() {
    let mut m = Manager::default();
    for _ in 0..105 {
        add(&mut m, "hline");
    }
    let mut steps = 0;
    while m.undo() {
        steps += 1;
    }
    assert_eq!(steps, 100);
    m.clear();
    assert!(!m.can_redo() || m.all().is_empty());
}

#[test]
fn clear_is_one_step_and_a_drag_back_adds_none() {
    let mut m = Manager::default();
    let id = add(&mut m, "trendline");
    add(&mut m, "ray");
    m.clear();
    assert!(m.undo());
    assert_eq!(m.all().len(), 2);
    let rev = m.revision();
    let start = m.get(&id).unwrap().anchors.clone();
    m.begin();
    m.amend(&id, |d| d.anchors[0].price += 1.0);
    m.amend(&id, |d| d.anchors = start.clone());
    m.commit();
    assert_eq!(m.revision(), rev);
}

#[test]
fn loading_empties_history_selection_and_drag() {
    let mut m = Manager::default();
    let id = add(&mut m, "hline");
    m.select(Some(&id));
    m.begin();
    m.load(&json!({ "version": 1, "drawings": [] })).unwrap();
    assert!(!m.can_undo() && !m.can_redo() && m.selected().is_none() && m.all().is_empty());
    assert!(m.load(&Value::Null).is_err());
}

#[test]
fn templates_apply_except_the_text() {
    let mut m = Manager::default();
    let id = add(&mut m, "text");
    m.edit(&id, |d| {
        d.style.color = Some("#123456".into());
        d.style.text = Some("mine".into());
    });
    let next = add(&mut m, "text");
    let style: &DrawingStyle = &m.get(&next).unwrap().style;
    assert_eq!(style.color.as_deref(), Some("#123456"));
    assert_eq!(style.text.as_deref(), Some("Text"));
    m.settings.templates.clear();
    let third = add(&mut m, "text");
    assert_eq!(m.get(&third).unwrap().style.color.as_deref(), Some("#38c0fd"));
}

#[test]
fn order_and_lock_hide_all() {
    let mut m = Manager::default();
    let a = add(&mut m, "hline");
    let b = add(&mut m, "vline");
    m.bring_to_front(&a);
    assert_eq!(m.all()[1].id, a);
    m.send_to_back(&a);
    assert_eq!(m.all()[1].id, b);
    m.toggle_lock_all();
    assert!(m.all().iter().all(|d| d.locked));
    m.toggle_hide_all();
    assert!(m.all().iter().all(|d| !d.visible));
}

#[test]
fn bars_arriving_before_or_after_do_not_move_drawings() {
    let all = bars(300);
    let short = engine_with(all[100..250].to_vec());
    let long = engine_with(all.clone());
    let a = zentra_drawings::Anchor { time_ms: all[180].time_ms, price: 100.0 };
    let b = zentra_drawings::Anchor { time_ms: all[249].time_ms + 40 * HOUR, price: 100.0 };
    let gap = |e: &zentra_core::ChartEngine| {
        let v = view(e);
        (v.index_of_time(b.time_ms) - v.index_of_time(a.time_ms), v.time_of_index(v.index_of_time(a.time_ms)))
    };
    let (before, t) = gap(&short);
    assert_eq!(t, a.time_ms);
    assert!((before - 109.0).abs() < 1e-9);
    assert_eq!(view(&long).time_of_index(view(&long).index_of_time(a.time_ms)), a.time_ms);
}

#[test]
fn renko_magnet_placing_lands_under_the_pointer() {
    use zentra_drawings::{Controller, Input, Magnet, Mods, Pt};
    let mut e = engine();
    e.set_chart_type(zentra_core::ChartType::Renko);
    e.time_scale.right_offset = 0.0;
    let mut c = Controller::default();
    c.manager.settings.magnet = Magnet::Strong;
    c.set_tool(Some("vline"));
    let (x, i) = {
        let v = view(&e);
        let i = v.bars.len() - 3;
        (v.x_of_index(i as f64), i)
    };
    c.handle(&chart(&e), Input::Down { pos: Pt { x: x + 1.0, y: 300.0 }, mods: Mods::default(), at_ms: 1 });
    let v = view(&e);
    let got = v.x(c.manager.all()[0].anchors[0].time_ms);
    assert!((got - x).abs() < 0.5, "brick {i}: {got} vs {x}");
}

#[test]
fn the_next_drawing_starts_as_the_last_one_was_styled() {
    let mut m = Manager::default();
    let colour = |m: &Manager, id: &str| m.get(id).unwrap().style.color.clone();
    let factory = zentra_drawings::default_style("rect").color;
    let first = add(&mut m, "rect");
    m.edit(&first, |d| d.style.color = Some("#111111".into()));
    let second = add(&mut m, "rect");
    assert_eq!(colour(&m, &second).as_deref(), Some("#111111"));

    // Moving an older drawing does not hand its look back, and its hours stay its own.
    m.edit(&second, |d| d.style.color = Some("#222222".into()));
    m.edit(&first, |d| d.anchors[0].price += 1.0);
    m.edit(&second, |d| d.style.show_on = Some(vec!["1".into()]));
    let third = add(&mut m, "rect");
    assert_eq!(colour(&m, &third).as_deref(), Some("#222222"));
    assert_eq!(m.get(&third).unwrap().style.show_on, None);

    // A cancelled visit to the settings leaves nothing behind.
    m.begin();
    m.edit_all(std::slice::from_ref(&third), |d| d.style.color = Some("#333333".into()));
    m.cancel();
    let fourth = add(&mut m, "rect");
    assert_eq!(colour(&m, &fourth).as_deref(), Some("#222222"));

    // Back to the built-in look: nothing is kept.
    m.edit(&fourth, |d| d.style = zentra_drawings::default_style("rect"));
    assert!(m.settings.templates.is_empty());
    let fifth = add(&mut m, "rect");
    assert_eq!(colour(&m, &fifth), factory);

    // Another tool is not touched, and an ink of the ground is not frozen.
    m.ink = Some("#ffffff");
    let note = add(&mut m, "text");
    m.edit(&note, |d| d.style.bold = Some(true));
    m.ink = Some("#000000");
    let note = add(&mut m, "text");
    assert_eq!((m.get(&note).unwrap().style.bold, m.get(&note).unwrap().style.text_color.as_deref()), (Some(true), Some("#000000")));
}
