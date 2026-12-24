//! The import over samples written by the old Zentra (made-up content, `reference/old-data`).

use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

use super::*;
use crate::state::import_app;

const EVERY_TOOL: &str = include_str!("../../../../reference/old-data/every-tool.json");
const FIRST_TOOLS: &str = include_str!("../../../../reference/old-data/first-tools-and-alert.json");
const TWO_CHARTS: &str = include_str!("../../../../reference/old-data/two-charts-and-preset.json");
const NOW: i64 = 1_798_020_000_000;

fn sample(raw: &str) -> BTreeMap<String, String> {
    serde_json::from_str(raw).unwrap()
}

fn json_of(raw: &str) -> Value {
    serde_json::from_str(raw).unwrap()
}

/// An empty folder of its own, with `old` and `native` in it.
fn folders() -> (PathBuf, PathBuf) {
    static N: AtomicU32 = AtomicU32::new(0);
    let base = std::env::temp_dir().join(format!("zentra-import-{}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
    let _ = fs::remove_dir_all(&base);
    fs::create_dir_all(base.join("old/presets")).unwrap();
    fs::create_dir_all(base.join("native")).unwrap();
    (base.join("old"), base.join("native"))
}

fn write_old(old: &Path, files: &BTreeMap<String, String>) {
    for (key, value) in files {
        fs::write(old.join("presets").join(format!("{key}.json")), value).unwrap();
    }
}

/// Every file below `dir` with its bytes.
fn tree(dir: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut out = BTreeMap::new();
    for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
        if entry.path().is_dir() {
            out.extend(tree(&entry.path()));
        } else {
            out.insert(entry.path(), fs::read(entry.path()).unwrap());
        }
    }
    out
}

#[test]
fn every_drawing_keeps_its_tool_and_its_anchors() {
    let mut kinds = BTreeSet::new();
    for raw in [EVERY_TOOL, FIRST_TOOLS] {
        let files = sample(raw);
        let old = json_of(&files["vela-desktop-drawings-EURUSD"]);
        let out = convert(&files);
        assert!(out.report.broken.is_empty(), "{:?}", out.report.broken);
        let lost: Vec<_> = out.report.lost.iter().filter(|l| l.0 == "drawing" || l.0 == "drawing_pane").collect();
        assert!(lost.is_empty(), "{lost:?}");
        let key = out.files.keys().find(|k| k.starts_with("native-drawings-")).unwrap();
        let new = json_of(&out.files[key]);
        assert_eq!(new["symbol"], "EURUSD");
        let (old, new) = (old["drawings"].as_array().unwrap(), new["drawings"].as_array().unwrap());
        assert_eq!(old.len(), new.len());
        for (o, n) in old.iter().zip(new) {
            let kind = o["type"].as_str().unwrap();
            kinds.insert(kind.to_string());
            assert_eq!(n["type"].as_str(), native_tool(kind), "{kind}");
            assert_eq!(n["id"], o["id"]);
            let points = |d: &Value| d["anchors"].as_array().unwrap().iter().map(|a| (a["time"].as_f64(), a["price"].as_f64())).collect::<Vec<_>>();
            assert_eq!(points(n), points(o), "{kind}");
        }
        // The app itself reads them all back.
        let mut manager = zentra_drawings::Manager::default();
        manager.load(&json_of(&out.files[key])).unwrap();
        assert_eq!(manager.all().len(), old.len());
    }
    assert_eq!(kinds.len(), 80);
}

#[test]
fn charts_layouts_and_shared_entries_come_over() {
    let files = sample(TWO_CHARTS);
    let out = convert(&files);
    assert!(out.report.broken.is_empty());
    let doc = Doc::load(Some(&out.files[WORKSPACE_KEY]), &[]).app;
    let tab = doc.windows[0].active_tab();
    assert_eq!(tab.workspace.layout().id(), "2h");
    assert_eq!(tab.workspace.active().symbol, "EURUSD");
    let layouts = &out.files[LAYOUTS_KEY];
    assert!(layouts.contains("My preset"), "{layouts}");
    assert_eq!(out.files["zentra.scripts"], files["zentra.scripts"]);
    let alerts = sample(FIRST_TOOLS);
    assert_eq!(convert(&alerts).files["vela-desktop-price-alerts"], alerts["vela-desktop-price-alerts"]);
}

#[test]
fn no_strategy_comes_over_running() {
    let mut files = sample(TWO_CHARTS);
    files.insert("zentra.strategies".into(), json!({"links": [{"id": "l1", "strategyId": "s", "chartId": "c", "magic": 1}]}).to_string());
    files.insert("zentra.algo.live".into(), json!([{"key": "l1"}]).to_string());
    let out = convert(&files);
    assert_eq!(json_of(&out.files["zentra.strategies"])["links"][0]["stopped"], "imported");
    assert!(out.report.lost.iter().any(|l| l.0 == "live_run" && l.2 == 1));
    assert!(!out.files.contains_key("zentra.algo.live"));
}

#[test]
fn a_damaged_or_unknown_entry_is_named_not_dropped() {
    let mut files = sample(TWO_CHARTS);
    files.insert("vela-desktop-drawings-EURUSD".into(), "{\"version\":1,".into());
    files.insert("something-new".into(), "1".into());
    let out = convert(&files);
    assert_eq!(out.report.broken, ["vela-desktop-drawings-EURUSD"]);
    assert!(out.report.lost.contains(&("key".into(), "something-new".into(), 1)));
    assert!(out.files.contains_key(WORKSPACE_KEY));
}

#[test]
fn the_first_start_imports_and_only_reads_the_old_folder() {
    let (old, native) = folders();
    write_old(&old, &sample(EVERY_TOOL));
    fs::create_dir_all(old.join("journal/shots")).unwrap();
    fs::write(old.join("journal/journal.json"), "{\"notes\":1}").unwrap();
    fs::write(old.join("journal/shots/a.png"), "picture").unwrap();
    // An earlier plain copy and its mark must not stop the import.
    fs::create_dir_all(native.join("presets")).unwrap();
    fs::write(native.join(".migrated_from_legacy"), "migrated").unwrap();
    let before = tree(&old);
    let Some(import_app::ImportDialog::Done(report)) = import_app::prepare(&native, Some(&old)) else { panic!("not imported") };
    assert_eq!((report.drawings, report.journal), (74, true));
    assert_eq!(tree(&old), before);
    assert_eq!(fs::read_to_string(native.join("journal/journal.json")).unwrap(), "{\"notes\":1}");
    assert_eq!(fs::read_to_string(native.join("journal/shots/a.png")).unwrap(), "picture");
    assert!(native.join(KEPT_FILE).exists() && native.join(REPORT_FILE).exists());
    assert!(!is_new(&native));
    // The next start leaves everything as it is.
    let after = tree(&native);
    assert!(import_app::prepare(&native, Some(&old)).is_none());
    assert_eq!(tree(&native), after);
}

#[test]
fn a_later_import_keeps_what_it_replaces_and_a_failed_one_changes_nothing() {
    let (old, native) = folders();
    write_old(&old, &sample(TWO_CHARTS));
    fs::create_dir_all(native.join("presets")).unwrap();
    let own = native.join("presets").join(format!("{WORKSPACE_KEY}.json"));
    fs::write(&own, "mine").unwrap();
    fs::write(native.join("presets/only-here.json"), "kept").unwrap();

    // A file that is no text stops the import.
    fs::write(old.join("presets/bad.json"), [0xff, 0xfe, 0x00]).unwrap();
    let before = tree(&native);
    assert!(stage(&old, &native).is_err());
    assert!(!apply_pending(&native, NOW).unwrap());
    assert_eq!(tree(&native), before);

    fs::remove_file(old.join("presets/bad.json")).unwrap();
    stage(&old, &native).unwrap();
    assert_eq!(fs::read_to_string(&own).unwrap(), "mine", "nothing moves before the next start");
    assert!(apply_pending(&native, NOW).unwrap());
    assert_ne!(fs::read_to_string(&own).unwrap(), "mine");
    assert_eq!(fs::read_to_string(native.join("presets/only-here.json")).unwrap(), "kept");
    let replaced = native.join("backups").join(format!("{}-replaced", stamp(NOW)));
    assert_eq!(fs::read_to_string(replaced.join("presets").join(format!("{WORKSPACE_KEY}.json"))).unwrap(), "mine");
}

/// Every branch that carries a setting over: the old type and property, then the native key
/// and value.
#[test]
fn drawing_settings_carry_over() {
    let cases: &[(&str, &str, Value, &str, Value)] = &[
        ("box", "midline", json!(true), "showMidline", json!(true)),
        ("box", "midColor", json!("#ff0000"), "midColor", json!("#ff0000")),
        ("box", "midWidth", json!(3), "midWidth", json!(3.0)),
        ("box", "midStyle", json!("dotted"), "midStyle", json!("dotted")),
        ("fibretracement", "showRatios", json!(false), "showRatios", json!(false)),
        ("fibretracement", "labelSide", json!("right"), "labelSide", json!("right")),
        ("fibretracement", "reverse", json!(true), "reverse", json!(true)),
        ("sonic", "showRatios", json!(false), "ratios", json!(false)),
        ("gannbox", "showAngles", json!(true), "angles", json!(true)),
        ("gannbox", "showLeftLabels", json!(false), "leftLabels", json!(false)),
        ("fixedrangevp", "anchor", json!("right"), "placement", json!("right")),
        ("fixedrangevp", "widthPct", json!(55), "widthPct", json!(55)),
        ("regressionchannel", "upperFill", json!("#11223344"), "upperFill", json!("#11223344")),
        ("anchoredvwap", "multiplier", json!(2), "multiplier", json!(2)),
        ("orderblock", "extend", json!("half"), "until", json!("half")),
        ("orderblock", "range", json!("wick"), "zone", json!("wick")),
        ("liquidity", "markSweep", json!(false), "markSweep", json!(false)),
        ("position", "lotSize", json!(100000), "lotSize", json!(100000)),
        ("position", "riskUnit", json!("money"), "riskUnit", json!("money")),
        ("position", "qtyPrecision", json!("3"), "qtyPrecision", json!("3")),
        ("position", "compact", json!(true), "compact", json!(true)),
        ("position", "stats", json!({ "rr": true, "pl": false }), "stats", json!(["rr"])),
        ("datepricerange", "showPrice", json!(false), "showPrice", json!(false)),
    ];
    for (kind, key, value, native, want) in cases {
        let old = json!({ "type": kind, "anchors": [], "props": { *key: value } });
        let mut losses = Losses::default();
        let out = drawing(&old, &mut losses);
        assert_eq!(&out["style"][*native], want, "{kind}.{key}");
    }
    let old = json!({ "type": "trendline", "anchors": [], "showOn": ["60", "D"] });
    assert_eq!(drawing(&old, &mut Losses::default())["style"]["showOn"], json!(["60", "D"]));
    let levels = json!([{ "ratio": 0, "timeEnabled": true }, { "ratio": 0.5, "timeEnabled": false }]);
    let old = json!({ "type": "gannbox", "anchors": [], "props": { "levels": levels } });
    assert_eq!(drawing(&old, &mut Losses::default())["style"]["timeLevels"], json!([0.0]));
    let old = json!({ "type": "sonic", "anchors": [], "props": { "waveCount": 3 } });
    let out = drawing(&old, &mut Losses::default());
    let on = out["style"]["levels"].as_array().unwrap().iter().filter(|l| l["visible"] != false).count();
    assert_eq!(on, 3);
}

#[test]
fn the_look_of_a_chart_comes_over_whole() {
    let tab = json!({
        "timeframeFavorites": ["D", "15S", "60"],
        "indicatorFavorites": ["rsi", "vpvr"],
        "charts": [{
            "id": "c1", "symbol": "EURUSD", "timeframe": "60",
            "statuslineParts": { "logo": true, "name": true, "market": false, "ohlc": false, "change": true },
            "rendererConfig": { "priceScale": { "bidAskLines": true, "countdown": false, "priceLabel": true, "invert": true, "labelsVisible": true } },
            "indicators": { "manifest": [], "natives": [{ "type": "vpvr", "inputs": { "rows": 400, "upColor": "#5eb3de" }, "hidden": true }] }
        }]
    });
    let out = convert(&BTreeMap::from([("vela-desktop-mt5".to_string(), tab.to_string())]));
    assert!(out.report.lost.is_empty(), "{:?}", out.report.lost);
    let doc = json_of(&out.files["native-workspace"]);
    assert_eq!(doc["timeframeFavorites"], json!(["D", "15S", "60"]));
    assert_eq!(doc["indicatorFavorites"], json!(["rsi", "vpvr"]));
    let chart = &doc["windows"][0]["tabs"][0]["state"]["charts"][0];
    let config = &chart["rendererConfig"];
    assert_eq!((&config["bidAskLines"], &config["countdown"], &config["invertScale"]), (&json!(true), &json!(false), &json!(true)));
    assert_eq!((&chart["statuslineParts"]["ohlc"], &chart["statuslineParts"]["change"]), (&json!(false), &json!(true)));
    let profile = &chart["indicators"][0];
    assert_eq!((&profile["id"], &profile["visible"], &profile["inputs"]["rows"]), (&json!("vpvr"), &json!(false), &json!(400)));
}
