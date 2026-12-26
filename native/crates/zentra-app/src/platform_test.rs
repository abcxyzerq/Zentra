//! The start rule, each platform's own files, and the switch between platforms.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use zentra_workspace::platform::Platform;

use crate::state::import_app::ImportDialog;
use crate::state::platform_app::{Begin, Dirs, PlatformMsg, Start, begin, decide, read_choice, write_choice};
use crate::state::script_store::{SavedScript, new_id};
use crate::state::{App, Message};

fn folder() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("zentra-platform-{}", new_id()));
    fs::create_dir_all(&dir).unwrap();
    dir
}

/// Every file below `dir` with its bytes.
fn tree(dir: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut out = BTreeMap::new();
    let mut open = vec![dir.to_path_buf()];
    while let Some(d) = open.pop() {
        for entry in fs::read_dir(d).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.is_dir() { open.push(path) } else { out.insert(path.strip_prefix(dir).unwrap().to_path_buf(), fs::read(&path).unwrap()); }
        }
    }
    out
}

fn put(root: &Path, file: &str, text: &str) {
    let path = root.join(file);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

fn save(app: &mut App) {
    let generation = app.save_generation;
    let _ = app.update(Message::SaveWorkspace(generation));
}

#[test]
fn the_start_rule() {
    let saved = |s: &str| Ok(Some(s.to_string()));
    assert_eq!(decide(saved("crypto"), true), Start::Open(Platform::Crypto));
    assert_eq!(decide(Ok(None), true), Start::Open(Platform::Forex));
    assert_eq!(decide(Ok(None), false), Start::Pick);
    assert_eq!(decide(saved("stocks"), true), Start::Pick);
    assert_eq!(decide(saved("futures"), true), Start::Pick, "not available yet");
    assert_eq!(decide(Err("denied".into()), true), Start::Pick);
}

#[test]
fn forex_keeps_the_root_and_the_others_get_a_folder() {
    let root = PathBuf::from("Z");
    assert_eq!(Dirs::new(Some(root.clone()), Platform::Forex).platform, Some(root.clone()));
    assert_eq!(Dirs::new(Some(root.clone()), Platform::Crypto).platform, Some(root.join("platforms").join("crypto")));
    assert!(Dirs::new(None, Platform::Crypto).platform.is_none());
}

#[test]
fn a_new_root_asks_and_a_used_one_opens_forex() {
    let root = folder();
    assert_eq!(begin(&root, None, None).start, Start::Pick);
    assert!(tree(&root).is_empty());
    assert_eq!(begin(&root, None, Some(Platform::Crypto)).start, Start::Open(Platform::Crypto));
    assert!(tree(&root).is_empty(), "a forced platform is not saved");

    put(&root, "journal/journal.json", "{}");
    assert_eq!(begin(&root, None, None).start, Start::Open(Platform::Forex));
    assert_eq!(read_choice(&root).unwrap().as_deref(), Some("forex"));
}

#[test]
fn the_old_zentra_is_imported_on_forex_only() {
    let (root, old) = (folder(), folder());
    put(&old, "presets/vela-desktop.json", "{not json");
    write_choice(&root, Platform::Crypto).unwrap();
    let before = tree(&root);
    let Begin { start, imported, .. } = begin(&root, Some(&old), None);
    assert_eq!((start, imported.is_none()), (Start::Open(Platform::Crypto), true));
    assert_eq!(tree(&root), before);

    // An import that fails still belongs to someone who used the old app.
    let root = folder();
    fs::create_dir_all(old.join("presets/vela-desktop-tabs.json")).unwrap();
    let Begin { start, imported, .. } = begin(&root, Some(&old), None);
    assert_eq!(start, Start::Open(Platform::Forex));
    assert!(matches!(imported, Some(ImportDialog::Failed(_))), "{imported:?}");
}

#[test]
fn an_upgrade_opens_forex_with_the_same_files() {
    let source = folder();
    let mut app = App::new_in(source.clone());
    let _ = app.update(Message::AddTab);
    save(&mut app);
    let root = folder();
    put(&root, "presets/native-workspace.json", &fs::read_to_string(source.join("presets/native-workspace.json")).unwrap());
    put(&root, "presets/vela-desktop-price-alerts.json", r#"[{"symbol":"EURUSD","price":1.2}]"#);
    put(&root, "journal/journal.json", "{}");
    let before = tree(&root);
    assert_eq!(begin(&root, None, None).start, Start::Open(Platform::Forex));
    let app = App::new_on(root.clone(), Platform::Forex);
    assert_eq!(app.doc.windows[0].tabs.len(), 2);
    assert_eq!(app.trading.alerts.0.len(), 1);
    let mut after = tree(&root);
    assert!(after.remove(&PathBuf::from("presets/zentra.platform.json")).is_some());
    assert_eq!(after, before);
}

#[test]
fn platforms_keep_their_own_files() {
    let root = folder();
    let mut forex = App::new_on(root.clone(), Platform::Forex);
    let _ = forex.update(Message::AddTab);
    save(&mut forex);
    put(&root, "presets/vela-desktop-price-alerts.json", r#"[{"symbol":"EURUSD","price":1.2}]"#);
    put(&root, "presets/native-layouts.json", "{}");
    let before = tree(&root);

    let mut crypto = App::new_on(root.clone(), Platform::Crypto);
    assert_eq!(crypto.platform, Platform::Crypto);
    assert_eq!(crypto.doc.windows[0].tabs.len(), 1);
    assert_eq!(crypto.workspace().active().symbol, "BTCUSDT");
    assert!(crypto.trading.alerts.0.is_empty());
    let _ = crypto.update(Message::SelectTimeframe("5".into()));
    save(&mut crypto);
    let mut after = tree(&root);
    after.retain(|p, _| !p.starts_with("platforms"));
    assert_eq!(after, before);
    assert!(root.join("platforms/crypto/presets/native-workspace.json").exists());
    assert_eq!(App::new_on(root, Platform::Crypto).workspace().active().timeframe, "5");
}

#[test]
fn scripts_and_the_trade_display_are_shared() {
    let root = folder();
    let mut crypto = App::new_on(root.clone(), Platform::Crypto);
    crypto.scripts.save(SavedScript::new("Mine", "// nothing"), 1);
    crypto.trading.display.telegram_chat = "42".into();
    crypto.save_display();
    let forex = App::new_on(root, Platform::Forex);
    assert!(forex.scripts.list().iter().any(|s| s.name == "Mine"));
    assert_eq!(forex.trading.display.telegram_chat, "42");
}

#[test]
fn a_damaged_crypto_workspace_opens_bitcoin() {
    let root = folder();
    put(&root, "platforms/crypto/presets/native-workspace.json", "{not json");
    let app = App::new_on(root.clone(), Platform::Crypto);
    assert_eq!(app.workspace().active().symbol, "BTCUSDT");
    assert!(app.last_error.is_some());
    assert_eq!(fs::read_to_string(root.join("platforms/crypto/presets/native-workspace.json.bad")).unwrap(), "{not json");
}

thread_local! {
    static STARTED: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}

fn started() -> u32 {
    STARTED.get()
}

fn restart() -> Result<(), String> {
    STARTED.set(STARTED.get() + 1);
    Ok(())
}

/// A Forex/CFD app with files, whose restart is only counted.
fn switchable() -> (App, PathBuf) {
    let root = folder();
    write_choice(&root, Platform::Forex).unwrap();
    let mut app = App::new_on(root.clone(), Platform::Forex);
    app.relaunch = restart;
    (app, root)
}

fn ask(app: &mut App, p: Platform) {
    let _ = app.update(Message::Platform(PlatformMsg::Ask(p)));
}

fn chosen(root: &Path) -> String {
    read_choice(root).unwrap().unwrap()
}

const CRYPTO: &str = "platforms/crypto/presets/native-workspace.json";

#[test]
fn switching_saves_and_relaunches_once() {
    let (mut app, root) = switchable();
    let _ = app.update(Message::ToggleTheme);
    let theme = app.theme_id().to_string();
    let _ = app.update(Message::AddTab);
    ask(&mut app, Platform::Crypto);
    ask(&mut app, Platform::Crypto);
    assert_eq!((started(), app.switching, chosen(&root).as_str()), (1, true, "crypto"));
    assert!(!app.may_trade());
    assert_eq!(App::new_on(root.clone(), Platform::Forex).doc.windows[0].tabs.len(), 2, "what was not saved yet is");
    let crypto = App::new_on(root, Platform::Crypto);
    assert_eq!((crypto.workspace().active().symbol.as_str(), crypto.theme_id()), ("BTCUSDT", theme.as_str()));
}

#[test]
fn only_another_platform_that_can_open_is_switched_to() {
    let (mut app, root) = switchable();
    ask(&mut app, Platform::Forex);
    ask(&mut app, Platform::Futures);
    assert_eq!((started(), app.switching, chosen(&root).as_str()), (0, false, "forex"));
    let mut demo = App::new_for_test();
    demo.relaunch = restart;
    ask(&mut demo, Platform::Crypto);
    assert_eq!((started(), demo.switching), (0, false), "a demo run has no choice to save");
}

/// Nothing started, and orders may leave again.
fn stayed(app: &App) {
    assert_eq!((started(), app.switching), (0, false));
    assert!(app.last_error.is_some() && app.may_trade());
}

#[test]
fn a_failed_save_stays_however_often_it_is_tried() {
    let (mut app, root) = switchable();
    let file = root.join("presets/native-workspace.json");
    let _ = fs::remove_file(&file);
    fs::create_dir_all(&file).unwrap();
    for _ in 0..2 {
        app.last_error = None;
        ask(&mut app, Platform::Crypto);
        stayed(&app);
    }
    assert_eq!(chosen(&root), "forex");
}

#[test]
fn a_choice_that_cannot_be_written_stays() {
    let (mut app, root) = switchable();
    let file = root.join("presets/zentra.platform.json");
    fs::remove_file(&file).unwrap();
    fs::create_dir(&file).unwrap();
    ask(&mut app, Platform::Crypto);
    stayed(&app);
}

#[test]
fn a_failed_relaunch_puts_the_choice_back() {
    let (mut app, root) = switchable();
    app.relaunch = || Err("no such file".into());
    ask(&mut app, Platform::Crypto);
    stayed(&app);
    assert!(app.last_error.as_ref().unwrap().contains("no such file"));
    assert_eq!(chosen(&root), "forex");
}

#[test]
fn a_damaged_target_is_left_alone() {
    let (mut app, root) = switchable();
    put(&root, CRYPTO, "{not json");
    ask(&mut app, Platform::Crypto);
    assert_eq!(started(), 1);
    assert_eq!(fs::read_to_string(root.join(CRYPTO)).unwrap(), "{not json");
}

#[test]
fn the_new_process_waits_for_the_port() {
    use std::time::Duration;
    let old = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = old.local_addr().unwrap().port();
    let holder = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(300));
        old.set_nonblocking(true).unwrap();
        old.accept().is_ok()
    });
    let got = crate::state::instance::claim_after(port, Duration::from_secs(10));
    assert!(matches!(got, Some(Some(_))));
    assert!(!holder.join().unwrap(), "the old process was asked to show itself");
}

/// Forex with a shortcut and a theme that a new app does not have.
fn dressed() -> (App, PathBuf, String) {
    let (mut app, root) = switchable();
    app.doc.rest.insert("shortcuts".into(), serde_json::json!({ "own": "Alt+Q" }));
    let _ = app.update(Message::ToggleTheme);
    let theme = app.theme_id().to_string();
    save(&mut app);
    (app, root, theme)
}

fn back_to_forex(root: &Path, theme: &str) {
    let mut crypto = App::new_on(root.to_path_buf(), Platform::Crypto);
    crypto.relaunch = restart;
    // Closed and opened once more in between, so what it shows is also what it saved.
    save(&mut crypto);
    let mut crypto = App::new_on(root.to_path_buf(), Platform::Crypto);
    crypto.relaunch = restart;
    ask(&mut crypto, Platform::Forex);
    let forex = App::new_on(root.to_path_buf(), Platform::Forex);
    assert_eq!((forex.doc.rest.get("shortcuts"), forex.theme_id()), (Some(&serde_json::json!({ "own": "Alt+Q" })), theme));
}

#[test]
fn a_damaged_target_does_not_cost_the_first_one_its_look() {
    let (mut app, root, theme) = dressed();
    put(&root, CRYPTO, "{not json");
    ask(&mut app, Platform::Crypto);
    back_to_forex(&root, &theme);
}

#[test]
fn a_platform_opened_without_a_switch_looks_like_the_other() {
    let (_, root, theme) = dressed();
    back_to_forex(&root, &theme);
}

#[test]
fn an_alert_crossed_while_away_fires_on_the_return() {
    let (mut app, root) = switchable();
    app.trading.alerts.add("EURUSD", 1.1);
    app.alert_tick("EURUSD", 1.095);
    ask(&mut app, Platform::Crypto);
    let mut app = App::new_on(root, Platform::Forex);
    app.trading.display.notify = false;
    app.alert_tick("EURUSD", 1.105);
    assert!(app.trading.alerts.0.is_empty() && app.notice.is_some());
}

#[test]
fn alerts_that_cannot_be_saved_stay() {
    let (mut app, root) = switchable();
    app.trading.alerts.add("EURUSD", 1.1);
    fs::create_dir_all(root.join("presets/vela-desktop-price-alerts.json")).unwrap();
    ask(&mut app, Platform::Crypto);
    stayed(&app);
}
