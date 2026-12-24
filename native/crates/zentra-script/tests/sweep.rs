//! `desktop-algo-sweep-inputs`, against `zentra-algo`'s sweep.

mod common;

use common::inputs;
use serde_json::{Value, json};
use zentra_algo::script::{InputSpec, InputType};
use zentra_algo::sweep::{
    RankBy, RunFigures, SweepAxis, SweepRange, TopK, axis_length, axis_value_at, choice_options, combination_at, combinations, is_choice_sweepable,
    is_numeric_sweepable, range_values, rank_runs, retain_top_runs, run_count, sweep_count, sweepable,
};

#[test]
fn lists_the_values_of_a_range_both_ends_included() {
    let values = |from, to, step, int| range_values(SweepRange { from, to, step }, int);
    assert_eq!(values(5.0, 20.0, 5.0, true), [5.0, 10.0, 15.0, 20.0]);
    assert_eq!(values(20.0, 5.0, 5.0, true), [5.0, 10.0, 15.0, 20.0]);
    assert_eq!(values(0.1, 0.3, 0.1, false), [0.1, 0.2, 0.3]);
    // An int input never repeats a value when the step is under one.
    assert_eq!(values(1.0, 2.0, 0.4, true), [1.0, 2.0]);
    assert_eq!(values(1.0, 1.6, 0.4, true), [1.0]);
    assert!(values(1.0, 2.0, 0.0, true).is_empty());
    assert!(values(f64::NAN, 2.0, 1.0, true).is_empty());
}

#[test]
fn makes_every_combination_over_the_base_inputs() {
    let swept = [("fast", vec![json!(5), json!(10)]), ("slow", vec![json!(20), json!(30), json!(40)])];
    let combos = combinations(&inputs(json!({ "fast": 9, "slow": 21, "src": "close" })), &swept);
    assert_eq!(run_count(&[2, 3]), 6);
    assert_eq!(combos.len(), 6);
    assert_eq!(Value::from(combos[0].clone()), json!({ "fast": 5, "slow": 20, "src": "close" }));
    assert_eq!(Value::from(combos[5].clone()), json!({ "fast": 10, "slow": 40, "src": "close" }));
    assert_eq!(combinations(&inputs(json!({ "a": 1 })), &[]), [inputs(json!({ "a": 1 }))]);
}

#[test]
fn counts_and_decodes_large_sweeps_lazily() {
    let axes = [
        SweepAxis::range("a", 1.0, 100.0, 1.0, true),
        SweepAxis::range("b", 1.0, 100.0, 1.0, true),
        SweepAxis::choices("stop", vec![json!("Sweep extreme"), json!("FVG edge")]),
    ];
    assert_eq!(axis_length(&axes[0]), 100.0);
    assert_eq!(axis_value_at(&axes[0], 99), json!(100));
    assert_eq!(sweep_count(&axes), 20_000.0);
    // First axis changes slowest, last axis changes fastest.
    let at = |i| Value::from(combination_at(&inputs(json!({ "fixed": 7 })), &axes, i));
    assert_eq!(at(0), json!({ "fixed": 7, "a": 1, "b": 1, "stop": "Sweep extreme" }));
    assert_eq!(at(1), json!({ "fixed": 7, "a": 1, "b": 1, "stop": "FVG edge" }));
    assert_eq!(at(2), json!({ "fixed": 7, "a": 1, "b": 2, "stop": "Sweep extreme" }));
    assert_eq!(at(19_999), json!({ "fixed": 7, "a": 100, "b": 100, "stop": "FVG edge" }));
}

fn figures(net: f64, profit_factor: Option<f64>, win_rate: Option<f64>, max_drawdown: f64, trades: u32) -> RunFigures {
    RunFigures { net, profit_factor, win_rate, max_drawdown, trades, split: None }
}

#[test]
fn ranks_runs_by_the_figure_asked_for_ties_by_net() {
    let runs = [
        ("a", figures(100.0, Some(1.5), Some(0.5), 80.0, 10)),
        ("b", figures(300.0, Some(1.2), Some(0.4), 200.0, 30)),
        ("c", figures(50.0, None, Some(1.0), 10.0, 2)),
        ("d", figures(0.0, None, None, 0.0, 0)),
    ];
    let ids = |by| rank_runs(&runs, |r| &r.1, by).iter().map(|r| r.0).collect::<String>();
    assert_eq!(ids(RankBy::Net), "bacd");
    // A run without a losing trade has an endless profit factor; one without trades the worst.
    assert_eq!(ids(RankBy::ProfitFactor), "cabd");
    assert_eq!(ids(RankBy::WinRate), "cabd");
    assert_eq!(ids(RankBy::Drawdown), "dcab");
}

#[test]
fn treats_option_lists_and_booleans_as_sweepable_choices() {
    let mut stop = InputSpec::new("stop", "Stop loss at", InputType::String, json!("Sweep extreme"));
    stop.options = Some(vec!["Sweep extreme".into(), "FVG edge".into()]);
    assert!(sweepable(&stop) && is_choice_sweepable(&stop) && !is_numeric_sweepable(&stop));
    assert_eq!(choice_options(&stop), [json!("Sweep extreme"), json!("FVG edge")]);
    let flag = InputSpec::new("filter", "Filter", InputType::Bool, json!(true));
    assert!(sweepable(&flag));
    assert_eq!(choice_options(&flag), [json!(true), json!(false)]);
    assert!(!sweepable(&InputSpec::new("note", "Note", InputType::String, json!("abc"))));
    assert!(is_numeric_sweepable(&InputSpec::new("pivot", "Pivot", InputType::Int, json!(5))));

    let combos = combinations(
        &inputs(json!({ "pivot": 5, "stop": "Sweep extreme", "filter": true })),
        &[("pivot", vec![json!(5), json!(7)]), ("stop", vec![json!("Sweep extreme"), json!("FVG edge")]), ("filter", vec![json!(true), json!(false)])],
    );
    assert_eq!(combos.len(), 8);
    assert_eq!(Value::from(combos[0].clone()), json!({ "pivot": 5, "stop": "Sweep extreme", "filter": true }));
    assert_eq!(Value::from(combos[7].clone()), json!({ "pivot": 7, "stop": "FVG edge", "filter": false }));
}

#[test]
fn retains_the_exact_top_k_for_every_ranking() {
    let all: Vec<(u32, RunFigures)> = (0..500u32)
        .map(|i| (i, figures(f64::from((i * 37) % 500), Some(0.5 + f64::from((i * 73) % 500) / 100.0), Some(f64::from((i * 19) % 100) / 100.0), f64::from((i * 97) % 500), 10)))
        .collect();
    let mut top = TopK::new(5);
    for item in &all {
        top.add(item.clone(), &item.1);
    }
    let kept = top.results();
    assert!(kept.len() <= 20);
    let best = |runs: &[(u32, RunFigures)], by| rank_runs(runs, |r| &r.1, by).iter().take(5).map(|r| r.0).collect::<Vec<_>>();
    for (by, _) in RankBy::ALL {
        assert_eq!(best(&kept, by), best(&all, by));
    }
    let ids = |runs: &[(u32, RunFigures)]| runs.iter().map(|r| r.0).collect::<Vec<_>>();
    assert_eq!(ids(&retain_top_runs(&all, |r| &r.1, 5)), ids(&kept));
}
