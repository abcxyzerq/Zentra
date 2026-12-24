//! Script indicators through the app, with the demo charts.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use crate::state::replay_app::ReplayMsg;
use crate::state::script_store::{SavedScript, new_id};
use crate::state::{App, Message, RightPanel, ScriptMsg};

const EMA: &str = "indicator('T', { overlay: true }); const n = input('length', 5); plot(ta.ema(close, n), 'E'); box(1, 3, high[2], low[2]); label(2, high[2], 'x');";

/// Takes results until no chart waits for one.
fn settle(app: &mut App) {
    let end = Instant::now() + Duration::from_secs(60);
    loop {
        let _ = app.update(Message::Script(ScriptMsg::Ready));
        if app.cells.values().all(|c| c.script_studies.iter().all(|s| !s.busy())) {
            return;
        }
        assert!(Instant::now() < end, "scripts did not finish");
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn add(app: &mut App, source: &str) -> String {
    let script = SavedScript::new("Mine", source);
    let id = script.id.clone();
    app.scripts.save(script, 1);
    let _ = app.update(Message::Script(ScriptMsg::Add(id.clone())));
    id
}

fn plotted(app: &App) -> Vec<Option<f64>> {
    let s = &app.script_studies[0];
    app.engine.indicators.get(&s.instance).and_then(|i| i.output.plots.first()).map(|p| p.values.clone()).unwrap_or_default()
}

fn saved_entry(app: &App) -> Value {
    app.workspace().active().rest["indicators"].as_array().unwrap().iter().find(|e| e["script"].is_string()).cloned().unwrap_or_default()
}

struct Temp(PathBuf);

impl Temp {
    fn new() -> Temp {
        let dir = std::env::temp_dir().join(format!("zentra-script-test-{}", new_id()));
        std::fs::create_dir_all(dir.join("presets")).unwrap();
        Temp(dir)
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn a_script_adds_draws_takes_inputs_and_comes_back_with_the_layout() {
    let mut app = App::new_for_test();
    let id = add(&mut app, EMA);
    settle(&mut app);
    let values = plotted(&app);
    assert_eq!(values.len(), app.engine.display_bars_ref().len());
    assert!(values.last().unwrap().is_some());
    assert_eq!(app.view_state.script_shapes[0].2.boxes.len(), 1);
    assert_eq!(app.view_state.script_shapes[0].2.labels.len(), 1);
    assert_eq!(saved_entry(&app)["id"], format!("script:{id}"));
    assert!(app.shown_indicators().iter().any(|i| i.1 == "T"));

    // A new input value runs again.
    let instance = app.script_studies[0].instance.clone();
    let _ = app.update(Message::Dialog(crate::state::dialogs::DialogMsg::OpenIndicator(instance)));
    let _ = app.update(Message::Dialog(crate::state::dialogs::DialogMsg::Set("length".into(), json!(20))));
    let _ = app.update(Message::Dialog(crate::state::dialogs::DialogMsg::Ok));
    settle(&mut app);
    assert_eq!(saved_entry(&app)["inputs"]["length"], 20);
    assert_ne!(plotted(&app), values);

    // The chart keeps the code after the script is deleted, and a reload runs it.
    app.scripts.remove(&id);
    let entry = saved_entry(&app);
    let mut other = App::new_for_test();
    other.edit_chart(|rest| {
        rest.insert("indicators".into(), json!([entry]));
    });
    let _ = other.update(Message::DismissError);
    settle(&mut other);
    assert_eq!(plotted(&other).len(), other.engine.display_bars_ref().len());
    assert_eq!(other.script_studies[0].inputs["length"], 20);

    // It moves to a panel of its own and back, and the layout keeps where.
    let instance = other.script_studies[0].instance.clone();
    use crate::state::{cell::Place, legend_app::LegendMsg};
    for (to, pane) in [(Place::New, instance.as_str()), (Place::Main, "main")] {
        assert_eq!(other.move_targets(&instance), [(to.clone(), None)]);
        let _ = other.update(Message::Legend(other.active.clone(), LegendMsg::Move(instance.clone(), to)));
        assert_eq!(other.engine.indicators.get(&instance).unwrap().pane_id, pane);
        assert_eq!(other.engine.panes.has_pane(&instance), pane != "main");
        assert_eq!(saved_entry(&other)["overPrice"], pane == "main");
    }

    let _ = other.update(Message::ToggleIndicatorVisible(instance.clone()));
    assert!(other.view_state.script_shapes.is_empty());
    let _ = other.update(Message::RemoveIndicator(instance.clone()));
    assert!(other.script_studies.is_empty() && other.engine.indicators.get(&instance).is_none());
}

#[test]
fn a_script_without_overlay_gets_its_own_pane() {
    let mut app = App::new_for_test();
    add(&mut app, "indicator('O', { overlay: false }); plot(close, 'c');");
    settle(&mut app);
    let instance = app.script_studies[0].instance.clone();
    assert_eq!(app.engine.indicators.get(&instance).unwrap().pane_id, instance);
    assert!(app.engine.panes.has_pane(&instance));
    let _ = app.update(Message::RemoveIndicator(instance.clone()));
    assert!(!app.engine.panes.has_pane(&instance));
}

#[test]
fn an_endless_loop_is_an_error_and_the_app_never_waits() {
    let mut app = App::new_for_test();
    let id = add(&mut app, "indicator('L'); if (close.length) for (;;) {}");
    app.right_panel = RightPanel::Script;
    let _ = app.update(Message::Script(ScriptMsg::Pick(id)));
    let before = Instant::now();
    let _ = app.update(Message::Script(ScriptMsg::Run));
    for _ in 0..20 {
        let _ = app.update(Message::Script(ScriptMsg::Ready));
    }
    assert!(before.elapsed() < Duration::from_secs(2));
    settle(&mut app);
    assert!(app.script_studies[0].error.is_some());
    let (status, bad) = app.script_ui.status.clone().unwrap();
    assert!(bad && status.contains("longer than"), "{status}");
    assert!(app.shown_indicators().iter().any(|i| i.1.ends_with("(error)")));
    // Not tried again on the same bars.
    let _ = app.update(Message::DismissError);
    assert!(!app.script_studies[0].busy());
}

#[test]
fn an_error_marks_its_line() {
    let mut app = App::new_for_test();
    let id = add(&mut app, "indicator('E');\nif (close.length) nothing();");
    app.right_panel = RightPanel::Script;
    let _ = app.update(Message::Script(ScriptMsg::Pick(id)));
    let _ = app.update(Message::Script(ScriptMsg::Run));
    settle(&mut app);
    assert_eq!(app.script_ui.error_line, Some(1));
}

#[test]
fn a_result_for_other_code_is_dropped() {
    let mut app = App::new_for_test();
    add(&mut app, EMA);
    settle(&mut app);
    let instance = app.script_studies[0].instance.clone();
    let shown = plotted(&app);
    // Ask for a run, then change the inputs before it is taken.
    app.script_studies[0].restart();
    let _ = app.update(Message::DismissError);
    assert!(app.script_studies[0].busy());
    std::thread::sleep(Duration::from_millis(300));
    app.script_studies[0].inputs.insert("length".into(), json!(50));
    app.script_studies[0].restart();
    let _ = app.update(Message::Script(ScriptMsg::Ready));
    assert_eq!(plotted(&app), shown, "the old run was drawn");
    settle(&mut app);
    assert_ne!(plotted(&app), shown);
    assert_eq!(app.script_studies[0].instance, instance);
}

#[test]
fn replay_shows_only_the_cut_bars_comparisons_included() {
    let mut app = App::new_for_test();
    add(
        &mut app,
        "indicator('C', { overlay: false }); const s = input('other', 'GBPUSD', { type: 'symbol' }); plot(symbolBars(s).close, 'o'); plot(close, 'c');",
    );
    settle(&mut app);
    let whole = plotted(&app).len();
    let _ = app.update(Message::Replay(ReplayMsg::Command(crate::state::replay_app::ReplayCommand::Toggle)));
    let times = app.replay_times(&app.tab_id());
    let middle = times.len() / 2;
    let tab = app.tab_id();
    app.doc.tab_mut(&tab).unwrap().replay.as_mut().unwrap().seek(times[middle + 9], &times);
    let _ = app.update(Message::Replay(ReplayMsg::Scrub(times[middle])));
    let _ = app.update(Message::Replay(ReplayMsg::ScrubDone));
    // Nothing of the longer run stays while the new one is under way.
    assert!(plotted(&app).len() <= app.engine.display_bars_ref().len());
    settle(&mut app);
    let values = plotted(&app);
    assert_eq!(values.len(), app.engine.display_bars_ref().len());
    assert!(values.len() < whole);
    let last = *app.engine.display_bars_ref().last().unwrap();
    let full = crate::state::study_app::demo_answer(&zentra_indicators::Request { symbol: "GBPUSD".into(), timeframe: app.engine.timeframe.clone(), limit: 300, from: None, to: None });
    let other = full.iter().find(|b| b.time_ms == last.time_ms).unwrap();
    assert!([Some(other.open), Some(other.close)].contains(values.last().unwrap()), "{values:?}");

    // Back further: the longer result must not stay a moment.
    let _ = app.update(Message::Replay(ReplayMsg::Scrub(times[middle / 2])));
    let _ = app.update(Message::Replay(ReplayMsg::ScrubDone));
    assert!(plotted(&app).len() <= app.engine.display_bars_ref().len());
}

#[test]
fn drafts_survive_a_restart_and_a_damaged_file_is_kept() {
    use iced::widget::text_editor::{Action, Edit};
    let dir = Temp::new();
    let id = {
        let mut app = App::new_in(dir.0.clone());
        let _ = app.update(Message::ToggleRightPanel(RightPanel::Script));
        let id = app.script_ui.current.clone().unwrap();
        let _ = app.update(Message::Script(ScriptMsg::Editor(crate::state::script_editor::EditorMsg::Action(Action::Edit(Edit::Insert('z'))))));
        assert!(app.script_dirty());
        let _ = app.update(Message::Script(ScriptMsg::WriteDrafts));
        id
    };
    let mut app = App::new_in(dir.0.clone());
    let _ = app.update(Message::ToggleRightPanel(RightPanel::Script));
    let _ = app.update(Message::Script(ScriptMsg::Pick(id.clone())));
    assert!(app.script_ui.editor.text().starts_with('z') && app.script_dirty());
    let _ = app.update(Message::Script(ScriptMsg::Save));
    assert!(!app.script_dirty() && app.scripts.draft(&id).is_none());

    let file = dir.0.join("presets/zentra.scripts.json");
    std::fs::write(&file, "{broken").unwrap();
    let app = App::new_in(dir.0.clone());
    assert!(app.scripts.error.is_some());
    assert!(std::fs::read_dir(dir.0.join("presets")).unwrap().flatten().any(|f| f.file_name().to_string_lossy().contains(".bad")));
}
