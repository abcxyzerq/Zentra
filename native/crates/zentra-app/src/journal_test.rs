//! The Journal: positions against `reference/ui/50` to `52`, the figures and filters, and saving.

use std::path::PathBuf;
use std::time::Instant;

use iced::advanced::layout::{Layout, Limits};
use iced::advanced::renderer::Headless;
use iced::advanced::widget::{Id, Operation, Tree};
use iced::widget::text_editor::{Action, Edit};
use iced::{Element, Rectangle, Renderer, Size};
use serde_json::{Value, json};
use zentra_chart::ChartPalette;

use crate::state::journal_app::{Area, Col, Field, JournalMsg as J, Owner, Tab};
use crate::state::{App, LaunchOptions, Message, RightPanel};
use crate::ui::journal_view;

#[derive(Default)]
struct Found {
    boxes: Vec<(Id, Rectangle)>,
    texts: Vec<(String, Rectangle)>,
}

impl Operation for Found {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
        operate(self);
    }
    fn container(&mut self, id: Option<&Id>, bounds: Rectangle) {
        if let Some(id) = id {
            self.boxes.push((id.clone(), bounds));
        }
    }
    fn text(&mut self, _id: Option<&Id>, bounds: Rectangle, text: &str) {
        self.texts.push((text.to_string(), bounds));
    }
}

impl Found {
    fn at(&self, name: &str) -> Rectangle {
        let id = Id::from(name.to_string());
        self.boxes.iter().find(|b| b.0 == id).unwrap_or_else(|| panic!("no element {name}")).1
    }

    fn shows(&self, text: &str) -> bool {
        self.texts.iter().any(|t| t.0 == text)
    }
}

fn renderer() -> Renderer {
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    let renderer = runtime
        .block_on(<Renderer as Headless>::new(zentra_chart::TABULAR, iced::Pixels(16.0), Some("tiny-skia")))
        .expect("a software renderer");
    for font in crate::fonts::all() {
        iced::advanced::graphics::text::font_system().write().unwrap().load_font(font);
    }
    renderer
}

fn find(mut element: Element<'_, Message>, size: Size, renderer: &Renderer) -> Found {
    let mut tree = Tree::new(&element);
    let node = element.as_widget_mut().layout(&mut tree, renderer, &Limits::new(Size::ZERO, size));
    let mut found = Found::default();
    element.as_widget_mut().operate(&mut tree, Layout::new(&node), renderer, &mut found);
    found
}

/// The covering Journal of a 1440 x 900 window, in window coordinates.
fn page(app: &App) -> Found {
    let size = Size::new(1396.0, 863.0);
    // The fonts come first: the page measures its figures while it is built.
    let renderer = renderer();
    let mut found = find(journal_view::covering(app, size, ChartPalette::dark()), size, &renderer);
    for (_, r) in found.boxes.iter_mut() {
        (r.x, r.y) = (r.x + 44.0, r.y + 37.0);
    }
    for (_, r) in found.texts.iter_mut() {
        (r.x, r.y) = (r.x + 44.0, r.y + 37.0);
    }
    found
}

fn reference_app(screen: &str) -> App {
    App::new_with_options(LaunchOptions { demo: true, demo_reference: true, open: Some(screen.into()), ..Default::default() }).0
}

/// A name, its left and top edge, and its size where the picture gives one.
type Want<'a> = (&'a str, f32, f32, Option<(f32, f32)>);

/// Elements stand where the picture has them.
fn stand(found: &Found, want: &[Want]) {
    let mut wrong = Vec::new();
    let mut near = |what: String, got: f32, want: f32| {
        if (got - want).abs() > 2.0 {
            wrong.push(format!("{what}: {got:.1} for {want:.1}"));
        }
    };
    for (name, x, y, size) in want {
        let got = found.at(name);
        near(format!("{name} x"), got.x, *x);
        near(format!("{name} y"), got.y, *y);
        if let Some((w, h)) = size {
            near(format!("{name} w"), got.width, *w);
            near(format!("{name} h"), got.height, *h);
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn overview_stands_and_counts_as_today() {
    let found = page(&reference_app("50"));
    stand(&found, &[
        ("top:dt:0", 65.0, 51.0, None),
        ("top:dd:0", 65.0, 69.0, None),
        ("top:dt:4", 504.9, 51.0, None),
        ("top:dt:6", 712.1, 51.0, None),
        ("top:dt:7", 834.6, 51.0, None),
        ("review", 1336.5, 244.8, Some((87.5, 26.0))),
        ("none", 1149.0, 290.8, Some((283.0, 18.0))),
        ("set-rules", 1356.1, 335.8, Some((67.9, 26.0))),
    ]);
    for text in ["+2,113.46", "2.30", "55.8%", "+40.64", "0.49", "−449.16", "25 of 44", "2 h 0 min", "52 to review", "Synced 12:45 · 105 new deals", "No trades closed today."] {
        assert!(found.shows(text), "{text}");
    }
}

#[test]
fn calendar_stands_where_today_has_it() {
    let found = page(&reference_app("51-calendar"));
    stand(&found, &[
        ("month", 65.0, 50.0, None),
        ("today", 991.3, 49.0, Some((52.7, 26.0))),
        ("month:dt:1", 206.3, 91.0, None),
        ("day:1", 367.1, 175.0, Some((150.6, 120.9))),
        ("day:12", 969.4, 295.9, Some((150.6, 120.9))),
        ("day:31", 668.3, 658.6, Some((150.6, 120.9))),
        ("day-name", 1157.0, 107.0, None),
        ("add-picture", 1157.0, 427.6, Some((83.8, 26.0))),
    ]);
    for text in ["December 2026", "+1,160.26", "11 of 17", "65.0%", "+319.45", "Week 1 · from 30 Nov", "4 days · 5 trades", "Wednesday 23 December"] {
        assert!(found.shows(text), "{text}");
    }
}

#[test]
fn reports_stand_where_today_has_them() {
    let found = page(&reference_app("51-reports"));
    stand(&found, &[
        ("group:0", 69.0, 96.0, None),
        ("group:3", 536.7, 96.0, None),
        ("group:4", 1004.3, 96.0, None),
        ("group:1", 69.0, 282.5, None),
        ("group:2", 69.0, 405.0, None),
        ("group:5", 1004.3, 186.5, None),
        ("group:7", 1004.3, 359.5, None),
        ("net-head:0", 348.7, 96.0, None),
    ]);
    for text in ["EURUSD", "+915.17", "69%", "2–8 h", "No setup yet. Add one when you review a trade."] {
        assert!(found.shows(text), "{text}");
    }
}

#[test]
fn trades_and_the_open_trade_stand_where_today_has_them() {
    let found = page(&reference_app("52"));
    stand(&found, &[
        ("th:0", 45.0, 82.0, Some((173.2, 32.0))),
        ("title", 1117.0, 49.0, None),
        ("position", 1193.0, 93.0, None),
        ("mark", 1309.3, 211.0, Some((114.7, 30.0))),
        ("sl", 1117.0, 279.0, Some((148.5, 34.0))),
        ("tp", 1275.5, 279.0, Some((148.5, 34.0))),
        ("add-picture", 1117.0, 663.8, Some((83.8, 26.0))),
        ("exec:0:0", 1117.0, 741.8, None),
        ("show", 1117.0, 795.8, Some((307.0, 30.0))),
    ]);
    // Column edges follow the longest text of each, which the shaper measures within a few pixels.
    for (i, x) in [(1, 218.2), (4, 491.4), (8, 911.4)] {
        let got = found.at(&format!("th:{i}")).x;
        assert!((got - x).abs() <= 4.0, "th:{i}: {got} for {x}");
    }
    for text in ["XAUUSD long", "3 of 52", "18 Dec, 12:48", "2,654.51", "1.67R", "Buy in", "0.5 @ 2,654.51", "+176.85"] {
        assert!(found.shows(text), "{text}");
    }
}

fn send(app: &mut App, m: J) {
    let _ = app.update(Message::Journal(m));
}

#[test]
fn filters_and_sorting_choose_the_rows() {
    let mut app = reference_app("51-trades");
    assert_eq!(app.journal.shown.len(), 52);
    send(&mut app, J::Wins(Some(true)));
    assert_eq!(app.journal.shown.len(), 29);
    send(&mut app, J::Wins(Some(false)));
    assert_eq!(app.journal.shown.len(), 23);
    send(&mut app, J::Wins(None));
    send(&mut app, J::Search("gold".into()));
    assert_eq!(app.journal.shown.len(), 0);
    assert!(page(&app).shows("No trades match."));
    send(&mut app, J::Search("xau".into()));
    assert!(app.journal.shown.iter().all(|&i| app.journal.trades[i].symbol == "XAUUSD"));
    send(&mut app, J::Search(String::new()));
    let computed = app.journal.computed;
    send(&mut app, J::Sort(Col::Net));
    let net: Vec<f64> = app.journal.shown.iter().map(|&i| app.journal.trades[i].net).collect();
    assert!(net.windows(2).all(|w| w[0] <= w[1]));
    send(&mut app, J::Sort(Col::Net));
    assert!(app.journal.trades[app.journal.shown[0]].net >= net[net.len() - 1]);
    send(&mut app, J::Scrolled(400.0));
    assert_eq!(app.journal.computed, computed, "sorting and scrolling compute no figures");
    send(&mut app, J::Reviewed(Some(true)));
    assert!(app.journal.shown.is_empty());
}

#[test]
fn the_other_pages_answer_their_controls() {
    let mut app = reference_app("51-calendar");
    send(&mut app, J::Month(-1));
    assert!(page(&app).shows("November 2026"));
    send(&mut app, J::Today);
    send(&mut app, J::Day("2026-12-18".into()));
    assert!(page(&app).shows("Friday 18 December"));
    send(&mut app, J::Tab(Tab::Reports));
    send(&mut app, J::AsTable(true));
    send(&mut app, J::ReportSort(0, 3));
    assert!(page(&app).shows("Avg"));
    send(&mut app, J::Open(None, true));
    assert_eq!(app.journal.tab, Tab::Trades);
    assert!(app.journal.selected.is_some());
    // Reviewing from the queue moves on.
    let first = app.journal.selected.clone();
    send(&mut app, J::MarkReviewed);
    assert_ne!(app.journal.selected, first);
    assert_eq!(app.journal.data.stats.to_review, 51);
    send(&mut app, J::Sync);
    assert_eq!(app.journal.status, "Synced 12:45", "nothing new the second time");
    assert_eq!(app.journal.trades.len(), 52);
    send(&mut app, J::Maximize(false));
    assert!(!app.journal_covers());
    send(&mut app, J::Close);
    assert!(app.right_panel == RightPanel::None);
}

struct Temp(PathBuf);

impl Temp {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("zentra-journal-test-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("journal")).unwrap();
        Temp(dir)
    }
    fn file(&self) -> PathBuf {
        self.0.join("journal").join("journal.json")
    }
    fn saved(&self) -> Value {
        serde_json::from_str(&std::fs::read_to_string(self.file()).unwrap()).unwrap()
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// `count` made-up closed trades, an hour apart.
fn made_up(count: i64) -> String {
    let deals: Vec<Value> = (0..count)
        .flat_map(|i| {
            let at = 1_700_000_000_000i64 + i * 3_600_000;
            let deal = |ticket: i64, time: i64, kind: &str, entry: &str, profit: f64| {
                json!({ "ticket": ticket, "position": i + 1, "time": time, "type": kind, "entry": entry, "symbol": "EURUSD",
                    "volume": 0.1, "price": 1.1, "sl": 1.09, "tp": 0, "commission": 0, "swap": 0, "fee": 0, "profit": profit })
            };
            [deal(2 * i + 1, at, "buy", "in", 0.0), deal(2 * i + 2, at + 60_000, "sell", "out", if i % 3 == 0 { -5.0 } else { 7.0 })]
        })
        .collect();
    json!({ "version": 1, "accounts": { "1@Test": { "login": 1, "server": "Test", "currency": "USD", "deals": deals, "syncedAt": 1 } },
        "trades": {}, "days": {} })
    .to_string()
}

fn open_in(dir: &Temp) -> App {
    let mut app = App::new_in(dir.0.clone());
    let _ = app.update(Message::HomeTool(RightPanel::Journal));
    app
}

#[test]
fn what_is_entered_is_kept_and_read_again() {
    let dir = Temp::new("keep");
    std::fs::write(dir.file(), made_up(3)).unwrap();
    let mut app = open_in(&dir);
    assert_eq!(app.journal.trades.len(), 3);
    let key = app.journal.trades[0].key.clone();
    send(&mut app, J::Select(Some(key.clone())));
    send(&mut app, J::Rate(4));
    assert_eq!(dir.saved()["trades"][&key]["rating"].as_f64(), Some(4.0), "a rating is written at once");
    send(&mut app, J::Field(Field::Tags, "London, A+".into()));
    send(&mut app, J::Field(Field::Sl, "1.08".into()));
    send(&mut app, J::Edit(Area::Notes, Action::Edit(Edit::Paste(std::sync::Arc::new("waited for the retest".into())))));
    send(&mut app, J::Edit(Area::TodayPlan, Action::Edit(Edit::Insert('x'))));
    let picture = dir.0.join("shot.png");
    std::fs::write(&picture, b"not really a picture").unwrap();
    send(&mut app, J::PictureFiles(Owner::Trade(key.clone()), vec![picture]));
    send(&mut app, J::EditRules);
    send(&mut app, J::Rule(2, "500".into()));
    send(&mut app, J::Rule(4, "3".into()));
    send(&mut app, J::SaveRules);
    let _ = app.update(Message::WindowCloseRequested(iced::window::Id::unique()));

    let saved = dir.saved();
    assert_eq!(saved["trades"][&key]["notes"], "waited for the retest");
    assert_eq!(saved["trades"][&key]["tags"], json!(["London", "A+"]));
    assert_eq!(saved["accounts"]["1@Test"]["rules"]["maxLoss"].as_f64(), Some(500.0));
    assert!(saved["days"].as_object().unwrap().values().any(|d| d["plan"] == "x"));
    let shot = saved["trades"][&key]["shots"][0]["file"].as_str().unwrap().to_string();
    let kept = dir.0.join("journal").join("shots").join(&shot);
    assert!(kept.exists());

    let mut app = open_in(&dir);
    send(&mut app, J::Select(Some(key.clone())));
    assert_eq!(app.journal.fields.text[Field::Tags as usize], "London, A+");
    assert_eq!(app.journal.fields.notes.text().trim_end(), "waited for the retest");
    assert_eq!(app.journal.rules().unwrap().max_trades, Some(3.0));
    send(&mut app, J::RemovePicture(Owner::Trade(key.clone()), shot));
    assert!(!kept.exists());
    assert!(dir.saved()["trades"][&key].get("shots").is_none());
}

#[test]
fn an_unreadable_journal_is_shown_and_never_written() {
    for (name, file, bytes) in [("json", "journal.json", "{ broken"), ("db", "journal.db", "not a database at all, just text")] {
        let dir = Temp::new(name);
        std::fs::write(dir.0.join("journal").join(file), bytes).unwrap();
        let mut app = open_in(&dir);
        assert!(app.journal.error().is_some(), "{name}");
        assert!(page(&app).shows("The journal could not be read"), "{name}");
        send(&mut app, J::Sync);
        send(&mut app, J::EditRules);
        send(&mut app, J::SaveRules);
        send(&mut app, J::Edit(Area::TodayPlan, Action::Edit(Edit::Insert('x'))));
        let _ = app.update(Message::WindowCloseRequested(iced::window::Id::unique()));
        assert_eq!(std::fs::read_to_string(dir.0.join("journal").join(file)).unwrap(), bytes, "{name}");
        assert_eq!(dir.file().exists(), name == "json", "{name}");
    }
}

#[test]
fn a_failed_write_keeps_the_change_for_the_next_try() {
    let dir = Temp::new("write");
    std::fs::write(dir.file(), made_up(1)).unwrap();
    let mut app = open_in(&dir);
    let key = app.journal.trades[0].key.clone();
    send(&mut app, J::Select(Some(key.clone())));
    // A folder where the file belongs refuses the write.
    std::fs::remove_file(dir.file()).unwrap();
    std::fs::create_dir(dir.file()).unwrap();
    send(&mut app, J::Rate(5));
    assert!(app.journal.save_error.is_some());
    std::fs::remove_dir(dir.file()).unwrap();
    assert!(app.journal.save_now());
    assert!(app.journal.save_error.is_none());
    assert_eq!(dir.saved()["trades"][&key]["rating"].as_f64(), Some(5.0));
}

#[test]
fn twenty_thousand_trades_open_again_at_once_and_draw_only_what_shows() {
    let dir = Temp::new("many");
    std::fs::write(dir.file(), made_up(20_000)).unwrap();
    let started = Instant::now();
    let mut app = open_in(&dir);
    let first = started.elapsed();
    assert_eq!(app.journal.trades.len(), 20_000);
    send(&mut app, J::Close);
    let started = Instant::now();
    let _ = app.update(Message::HomeTool(RightPanel::Journal));
    let again = started.elapsed();
    send(&mut app, J::Tab(Tab::Trades));
    let renderer = renderer();
    let size = Size::new(1396.0, 863.0);
    let started = Instant::now();
    let found = find(journal_view::covering(&app, size, ChartPalette::dark()), size, &renderer);
    let drawn = started.elapsed();
    let rows = found.boxes.iter().filter(|b| (0..20_000).any(|n| b.0 == Id::from(format!("td:{n}:0")))).count();
    eprintln!("20k trades: first {first:?}, again {again:?}, layout of the table {drawn:?}, {rows} rows built");
    assert!(rows > 0 && rows < 40);
    assert!(again.as_millis() < 100, "{again:?}");
}

#[test]
fn show_on_chart_docks_and_turns_the_chart_to_the_trade() {
    let mut app = reference_app("52");
    send(&mut app, J::ShowOnChart);
    assert!(!app.journal_covers() && app.right_panel == RightPanel::Journal);
    assert_eq!(app.cells[&app.active].want.0, "XAUUSD");

    // A trade of the market already on the chart: the view goes back to its times at once.
    let mut app = reference_app("51-trades");
    let key = app.journal.trades.iter().find(|t| t.symbol == "EURUSD").map(|t| t.key.clone());
    send(&mut app, J::Select(key));
    send(&mut app, J::ShowOnChart);
    assert!(app.cells[&app.active].engine.time_scale.right_offset < 0.0);
}
