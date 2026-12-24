use super::*;
use crate::state::LaunchOptions;

fn app() -> App {
    let (mut app, _) = App::new_with_options(LaunchOptions { demo: true, demo_reference: true, ..Default::default() });
    for (id, source) in [("ema", REFERENCE_STRATEGY), ("broken", "strategy('x'); nothing();")] {
        let mut script = SavedScript::new(id, source);
        script.id = id.into();
        app.scripts.save(script, 1);
    }
    app.right_panel = RightPanel::Backtest;
    app.backtest_pick("ema", true);
    let schema = zentra_script::compiler(REFERENCE_STRATEGY)().map(|c| script_schema(c.as_ref())).unwrap();
    app.backtest.schemas.insert(REFERENCE_STRATEGY.into(), schema);
    app
}

fn temp() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("zentra-backtest-{}", crate::state::script_store::new_id()));
    std::fs::create_dir_all(dir.join("presets")).unwrap();
    dir
}

/// What the job thread sends until it closes.
fn drain(mut rx: UnboundedReceiver<Event>) -> Vec<Event> {
    use iced::futures::StreamExt;
    iced::futures::executor::block_on(async move {
        let mut out = Vec::new();
        while let Some(e) = rx.next().await {
            out.push(e);
        }
        out
    })
}

/// The figures today's app shows for the same script, bars and dates.
#[test]
fn the_reference_strategy_over_the_reference_bars() {
    let mut app = app();
    app.backtest_run_here();
    let report = &app.backtest.detail().expect("a run").report;
    assert_eq!(report.stats.trades, 52);
    assert_eq!(format!("{:.2}", report.stats.net), "359.97");
    assert_eq!(format!("{:.2}", report.stats.profit_factor.unwrap()), "1.51");
    let result = app.backtest.result().unwrap();
    println!("status {} notes {:?}", app.backtest.status.text, notes_of(std::slice::from_ref(result)));
}

#[test]
fn a_sweep_with_the_check_fills_the_table_and_a_run_opens() {
    let mut app = app();
    let cfg = app.backtest.settings.sweep_mut("ema");
    cfg["on"] = true.into();
    cfg["ranges"] = json!({"fast": {"from": 6, "to": 18, "step": 4}, "slow": {"from": 20, "to": 60, "step": 10}});
    app.backtest.settings.oos_on = true;
    assert_eq!(app.backtest_total(), 20.0);
    app.backtest_run_here();
    let result = app.backtest.result().unwrap().clone();
    assert_eq!(result.total, 20);
    assert_eq!(result.runs.len(), 20);
    assert!(result.split_stats.values().all(|s| s.len() == 20 * SPLIT_STRIDE));
    assert!(app.backtest.swept());
    let best = &app.backtest.detail().expect("the best run").report.stats;
    assert_eq!((best.trades, format!("{:.2}", best.net), format!("{:.2}", best.profit_factor.unwrap())), (24, "813.74".into(), "4.77".into()));
    let other = result.runs.iter().map(MarketRun::key).find(|k| !result.details.contains_key(k)).unwrap();
    let _ = app.update_backtest(BacktestMsg::Select(other.clone()));
    // Its report comes from the job thread.
    let started = std::time::Instant::now();
    let (tx, rx) = unbounded();
    let run = result.runs.iter().find(|r| r.key() == other).unwrap();
    let request = detail_request(&result, run, RankBy::Net, app.journal_zone());
    app.backtest.runner.start(app.backtest.number, Job::Detail { strategy: "ema".into(), key: other.clone(), request: Box::new(request) }, Arc::default(), tx);
    for e in drain(rx) {
        app.backtest_event(e);
    }
    assert!(started.elapsed().as_secs() < 20);
    assert_eq!(app.backtest.active.as_deref(), Some(other.as_str()));
    assert_eq!(app.backtest.detail().unwrap().report.stats.trades, run.figures.trades as usize);
}

#[test]
fn stop_and_a_newer_run_drop_the_older_one() {
    let mut app = app();
    let first = app.backtest_start(None).unwrap();
    let _second = app.backtest_job(None).unwrap();
    for e in drain(first) {
        app.backtest_event(e);
    }
    assert!(app.backtest.results.is_empty(), "a replaced run's answer is dropped");
    let _ = app.update_backtest(BacktestMsg::Stop);
    assert!(app.backtest.running.is_none());
    assert_eq!(app.backtest.status.text, "Stopped.");

    // A long sweep stops at once.
    let cfg = app.backtest.settings.sweep_mut("ema");
    cfg["on"] = true.into();
    cfg["ranges"] = json!({"fast": {"from": 2, "to": 50, "step": 1}, "slow": {"from": 5, "to": 200, "step": 1}});
    let rx = app.backtest_start(None).unwrap();
    std::thread::sleep(std::time::Duration::from_millis(300));
    let stopped = std::time::Instant::now();
    let _ = app.update_backtest(BacktestMsg::Stop);
    // The channel closes when the thread lets the job go.
    let late = drain(rx);
    assert!(stopped.elapsed().as_millis() < 500, "{:?}", stopped.elapsed());
    assert!(!late.iter().any(|e| matches!(e, Event::Done(..))));
}

#[test]
fn too_many_combinations_are_refused() {
    let mut app = app();
    let cfg = app.backtest.settings.sweep_mut("ema");
    cfg["on"] = true.into();
    cfg["ranges"] = json!({"fast": {"from": 2, "to": 2000, "step": 1}, "slow": {"from": 5, "to": 200, "step": 1}});
    assert!(app.backtest_start(None).is_none());
    assert_eq!(app.backtest.status.kind, Kind::Error);
    assert!(app.backtest.status.text.contains("100,000"));
}

#[test]
fn a_failed_market_is_told_and_the_others_run() {
    let mut app = app();
    app.backtest.settings.symbols = vec!["EURUSD".into(), "NOPE".into()];
    app.backtest_run_here();
    let result = app.backtest.result().unwrap();
    assert_eq!(result.runs.len(), 1);
    assert!(result.notes.iter().any(|n| n.starts_with("NOPE 1h:")), "{:?}", result.notes);
}

#[test]
fn a_terminal_that_goes_away_fails_the_market_not_the_app() {
    let mut app = app();
    let (commands, mut sent) = tokio::sync::mpsc::unbounded_channel();
    app.mt5_tx = Some(commands.clone());
    let (tx, replies) = std::sync::mpsc::channel();
    let rx = app.backtest_start(Some(Data::Terminal { commands, replies })).unwrap();
    app.backtest.replies = Some(tx);
    let crate::mt5_sub::Mt5Command::BacktestBars { symbol, to_ms, from_ms, .. } = sent.blocking_recv().unwrap() else { panic!("bars are asked for") };
    assert_eq!(symbol, "EURUSD");
    assert!(from_ms < to_ms);
    app.backtest_bars(u64::MAX, Err(NOT_CONNECTED.into()));
    for e in drain(rx) {
        app.backtest_event(e);
    }
    assert_eq!(app.backtest.status.text, NOT_CONNECTED);
}

#[test]
fn settings_and_presets_keep_what_this_app_does_not_know() {
    let dir = temp();
    let old = r#"{"strategy":"a","tab":"overview","later":{"x":1},"values":{"a":{"inputs":{"fast":5},"props":{"initial_capital":500}}},"oos":{"on":true,"pct":9},"rankBy":"winRate"}"#;
    std::fs::write(dir.join("presets/zentra.backtest.json"), old).unwrap();
    std::fs::write(dir.join("presets/zentra.backtest.presets.json"), r#"{"a":[{"id":"1","name":"Mine","inputs":{"fast":7},"savedAt":5,"new":true},{"odd":1}]}"#).unwrap();
    let mut ui = BacktestUi::new(Some(dir.clone()));
    // Migrated: the old tab name, one strategy to a list, properties shared.
    assert_eq!(ui.settings.tab, Tab::Performance);
    assert_eq!(ui.settings.strategies, ["a"]);
    assert_eq!(ui.settings.props["initial_capital"], 500);
    assert_eq!((ui.settings.oos_on, ui.settings.oos_pct), (true, 1.0 / 3.0));
    assert_eq!(ui.settings.rank_by, RankBy::WinRate);
    ui.save();
    let saved: Value = serde_json::from_str(&std::fs::read_to_string(dir.join("presets/zentra.backtest.json")).unwrap()).unwrap();
    assert_eq!(saved["later"]["x"], 1);
    assert_eq!(saved["tab"], "performance");
    assert_eq!(saved["rules"]["minOosPF"], 1.0);
    assert_eq!(BacktestUi::new(Some(dir.clone())).settings, Settings::read(&saved));

    assert_eq!(presets_of(&ui.presets, "a").len(), 1);
    save_preset(&mut ui.presets, "a", " Mine ", &Inputs::new(), None, 9);
    ui.save_presets();
    let raw = std::fs::read_to_string(dir.join("presets/zentra.backtest.presets.json")).unwrap();
    assert!(raw.contains("\"odd\":1") && raw.contains("\"savedAt\":9") && !raw.contains("\"savedAt\":5"), "{raw}");

    std::fs::write(dir.join("presets/zentra.backtest.json"), "{broken").unwrap();
    let ui = BacktestUi::new(Some(dir.clone()));
    assert_eq!(ui.status.kind, Kind::Error);
    assert_eq!(std::fs::read_to_string(dir.join("presets/zentra.backtest.json.bad")).unwrap(), "{broken");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn the_export_is_written() {
    let mut app = app();
    app.backtest_run_here();
    for format in Format::ALL {
        let job = app.export_of(false, format).unwrap();
        let path = job.0.clone();
        let name = write_file(job).unwrap();
        assert!(name.ends_with(format.ext()), "{name}");
        assert!(std::fs::metadata(&path).unwrap().len() > 500, "{path:?}");
        std::fs::remove_file(path).unwrap();
    }
}

#[test]
fn the_script_panels_button_picks_the_strategy() {
    let mut app = app();
    app.backtest_pick("ema", false);
    assert!(app.backtest_picked().is_empty());
    app.right_panel = RightPanel::None;
    app.open_backtest("ema");
    let _ = app.backtest_after();
    assert_eq!(app.backtest_picked(), ["ema"]);
    assert_eq!(app.backtest_request, None);
}
