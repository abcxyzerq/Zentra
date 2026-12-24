//! The chart's own colours stay on the chart: menus, dialogs, panels and bars take the theme's.

use std::fs;
use std::path::Path;

#[test]
fn interface_files_do_not_read_the_charts_palette() {
    // What stands on the chart, or draws one.
    let on_the_chart = ["legend.rs", "legend_app.rs", "script_app.rs", "strategy_chart.rs", "cell.rs", "drawing_demo.rs", "drawing_view.rs"];
    // These two show the colours a magnifier takes from the candles, and a label's from the chart.
    let candles = ["drawing_bar.rs", "drawing_dialog.rs"];
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut found = Vec::new();
    for entry in fs::read_dir(source).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        if !name.ends_with(".rs") || name.contains("test") || on_the_chart.contains(&name.as_str()) {
            continue;
        }
        let mut text = fs::read_to_string(&path).unwrap();
        if candles.contains(&name.as_str()) {
            text = text.replace("view_state.palette.body_", "").replace("view_state.palette.text_muted", "");
        }
        if text.contains("view_state.palette") {
            found.push(name);
        }
    }
    assert!(found.is_empty(), "use view_state.ui here: {found:?}");
}
