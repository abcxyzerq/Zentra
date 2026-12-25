#![forbid(unsafe_code)]
// No console window in the release build. Output still goes to a redirected or piped handle
// (`> file`, `| Out-Host`); attaching to the parent's console would need `unsafe`.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod demo_data;
mod drawing_view;
mod fonts;
mod icons;
#[cfg(test)]
mod platform_test;
#[cfg(test)]
mod agent_test;
#[cfg(test)]
mod journal_test;
#[cfg(test)]
mod backtest_results_test;
#[cfg(test)]
mod layout_test;
#[cfg(test)]
mod pointer_test;
#[cfg(test)]
mod extras_test;
#[cfg(test)]
mod indicator_pictures_test;
#[cfg(test)]
mod replay_test;
mod feed;
mod mt5_sub;
mod overlays;
mod root;
#[cfg(test)]
mod script_test;
mod state;
mod theme;
mod ui;

use std::path::PathBuf;
use std::time::Duration;

use serde_json::json;
use zentra_chart::ChartInteraction;
use zentra_core::ChartType;
use zentra_workspace::platform::Platform;

use crate::root::Root;
use crate::state::{i18n, instance};
use crate::state::{App, ChartTypeOption, LaunchOptions, Message};

fn parse_chart_type(s: &str) -> Option<ChartType> {
    match s.to_ascii_lowercase().as_str() {
        "candlestick" | "candles" => Some(ChartType::Candlestick),
        "hollow-candle" | "hollow" => Some(ChartType::HollowCandle),
        "bar" | "ohlc" => Some(ChartType::Bar),
        "line" => Some(ChartType::Line),
        "area" => Some(ChartType::Area),
        "baseline" => Some(ChartType::Baseline),
        "columns" | "histogram" => Some(ChartType::Columns),
        "step-line" | "stepline" => Some(ChartType::StepLine),
        "heikin-ashi" | "heikinashi" | "ha" => Some(ChartType::HeikinAshi),
        "renko" => Some(ChartType::Renko),
        _ => None,
    }
}

/// The options of a start. Anything unknown is refused: a mistyped option must not leave the
/// user believing it did something.
fn parse_launch_options(args: impl IntoIterator<Item = String>) -> Result<LaunchOptions, String> {
    let mut opts = LaunchOptions::default();
    let (mut live, mut demo) = (false, false);
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        let mut value = || {
            args.next().filter(|v| !v.starts_with("--")).ok_or_else(|| {
                format!("{} {arg}", i18n::msg("cli.no_value", "This option needs a value:"))
            })
        };
        match arg.as_str() {
            "--live" => live = true,
            "--demo" => demo = true,
            "--demo-trade" => (opts.demo_trade, demo) = (true, true),
            "--demo-reference" => (opts.demo_reference, demo) = (true, true),
            "--demo-drawings" => (opts.demo_drawings, demo) = (true, true),
            "--demo-fail" => (opts.demo_fail, demo) = (Some(value()?), true),
            "--demo-tool" => (opts.demo_tool, demo) = (Some(value()?), true),
            "--demo-look" => (opts.demo_look, demo) = (Some(value()?), true),
            "--demo-layout" => (opts.demo_layout, demo) = (Some(value()?), true),
            "--demo-old" => (opts.demo_old, opts.demo_reference, demo) = (Some(PathBuf::from(value()?)), true, true),
            "--demo-bench" => (opts.demo_bench, opts.demo_reference, demo) = (true, true, true),
            "--demo-at" => (opts.demo_at, demo) = (Some(value()?), true),
            "--after-switch" => opts.after_switch = true,
            "--platform" => {
                let id = value()?;
                opts.platform = Some(Platform::from_id(&id).filter(|p| p.available()).ok_or_else(|| {
                    format!("{} {id}", i18n::msg("cli.platform", "Unknown platform:"))
                })?);
            }
            "--open" => opts.open = Some(value()?),
            "--crosshair" => opts.crosshair = true,
            "--light" => opts.light = true,
            "--theme" => opts.theme = Some(value()?),
            "--language" => opts.language = Some(value()?),
            "--chart-type" => {
                let name = value()?;
                opts.chart_type = Some(parse_chart_type(&name).ok_or_else(|| {
                    format!("{} {name}", i18n::msg("cli.chart_type", "Unknown chart type:"))
                })?);
            }
            "--screenshot" => opts.screenshot_path = Some(PathBuf::from(value()?)),
            _ => return Err(format!("{} {arg}", i18n::msg("cli.unknown", "Unknown option:"))),
        }
    }
    // Only `--live` (the installed shortcut passes it) opens the relay, the terminal and the
    // user's data; any demo option wins over it.
    opts.demo = demo || !live;
    Ok(opts)
}

fn run_smoke_test() -> Result<(), Box<dyn std::error::Error>> {
    let mut app = App::new_for_test();

    let _ = app.update(Message::SelectChartType(ChartTypeOption(ChartType::HeikinAshi)));
    let _ = app.update(Message::SelectChartType(ChartTypeOption(ChartType::Candlestick)));
    let _ = app.update(Message::AddIndicator("macd".to_string()));
    let added_id = app
        .engine
        .indicators
        .list()
        .last()
        .map(|i| i.instance_id.clone())
        .ok_or("expected added indicator")?;
    let _ = app.update(Message::ToggleIndicatorVisible(added_id.clone()));
    let _ = app.update(Message::RemoveIndicator(added_id));
    let _ = app.update(Message::ToggleTheme);
    let _ = app.update(Message::ToggleTheme);
    let _ = app.update(Message::Chart(ChartInteraction::PanPlot {
        delta_x: 32.0,
        delta_y: 0.0,
        plot_width: 1100.0,
        plot_height: 620.0,
    }));
    let _ = app.update(Message::Chart(ChartInteraction::ZoomTime {
        factor: 1.2,
        anchor_x: 550.0,
        plot_width: 1100.0,
    }));

    let summary = json!({
        "ok": true,
        "symbol": app.engine.symbol.ticker,
        "timeframe": app.engine.timeframe,
        "bars": app.engine.visible_bars().len(),
        "indicators": app.engine.indicators.list().len(),
        "panes": app.engine.panes.panes().len(),
        "catalog_size": app.engine.indicators.registry().list().len(),
        "theme": app.engine.options.theme,
    });
    println!("{summary}");
    Ok(())
}

fn main() -> iced::Result {
    if std::env::args().any(|a| a == "--smoke-test") {
        if let Err(err) = run_smoke_test() {
            eprintln!("smoke-test failed: {err}");
            std::process::exit(1);
        }
        return Ok(());
    }

    let opts = match parse_launch_options(std::env::args().skip(1)) {
        Ok(opts) => opts,
        Err(message) => {
            eprintln!("{message}");
            std::process::exit(2);
        }
    };
    // Only a live run owns data and ports; demo runs and screenshots may run beside it.
    if !opts.demo && opts.screenshot_path.is_none() {
        let claimed = if opts.after_switch { instance::claim_after(instance::PORT, Duration::from_secs(10)) } else { instance::claim(instance::PORT) };
        match claimed {
            None => return Ok(()),
            Some(listener) => listener.into_iter().for_each(instance::keep),
        }
    }
    state::cell::CALM.store(!zentra_backend::power::animations_on(), std::sync::atomic::Ordering::Relaxed);
    let _ = iced_winit::ON_POINTER.set(state::window_frame::show_pointer);
    let mut app = iced::daemon(move || Root::boot(opts.clone()), Root::update, Root::view);
    for font in fonts::all() {
        app = app.font(font);
    }
    app.subscription(Root::subscription)
        .theme(Root::theme)
        .title(Root::title)
        .default_font(zentra_chart::TABULAR)
        .antialiasing(true)
        .run()
}

#[cfg(test)]
mod tests {
    use super::*;

    // Parsing only: nothing here starts the app.
    fn parse(line: &str) -> Result<LaunchOptions, String> {
        parse_launch_options(line.split_whitespace().map(str::to_string))
    }

    #[test]
    fn only_live_alone_leaves_the_offline_mode() {
        assert!(parse("").unwrap().demo);
        assert!(!parse("--live").unwrap().demo);
        for demo in ["--demo", "--demo-trade", "--demo-reference", "--demo-drawings", "--demo-fail bars", "--demo-tool hline", "--demo-layout 2h"] {
            assert!(parse(demo).unwrap().demo, "{demo}");
            assert!(parse(&format!("--live {demo}")).unwrap().demo, "--live {demo}");
            assert!(parse(&format!("{demo} --live")).unwrap().demo, "{demo} --live");
        }
    }

    #[test]
    fn try_again_asks_the_relay_to_look_for_the_ports_once_more() {
        let mut app = App::new_for_test();
        let (retry, mut asked) = tokio::sync::mpsc::channel(1);
        let _ = app.update(Message::Feed(feed::FeedEvent::PortsTaken(retry)));
        assert!(app.ports_retry.is_some() && app.last_error.is_some());
        let _ = app.update(Message::RetryPorts);
        assert!(asked.try_recv().is_ok());
        assert!(app.ports_retry.is_none() && app.last_error.is_none());
    }

    #[test]
    fn a_platform_can_be_given_for_one_run() {
        assert_eq!(parse("--live --platform crypto").unwrap().platform, Some(Platform::Crypto));
        assert_eq!(parse("--live").unwrap().platform, None);
    }

    #[test]
    fn a_mistyped_option_ends_the_program() {
        for bad in ["--liv", "--Live", "live", "--live --demo-trad", "--open", "--screenshot --live", "--chart-type pie", "--platform stocks", "--live --platform futures"] {
            assert!(parse(bad).is_err(), "{bad}");
        }
    }
}
