//! The Journal's state and messages. It reads and writes `journal.json` through the backend's
//! store; a run without a data folder keeps everything in memory.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::Duration;

use iced::widget::canvas;
use iced::widget::text_editor::{Action, Content};
use iced::{Point, Task};
use serde_json::Value;
use zentra_backend::journal::JournalStore;
use zentra_journal::format as fmt;
use zentra_journal::pages::{self, Activity, DayBar, Month, TradeFilter};
use zentra_journal::store::{Journal, SAVE_DELAY_MS, SyncAccount};
use zentra_journal::time::{self, Zone};
use zentra_journal::{
    BreakdownRow, Dimension, JournalDeal, JournalStats, JournalTrade, PropRules, RuleProgress, account_trades, breakdown, daily_summary,
    day_key, equity_curve, journal_stats, rule_progress,
};
use zentra_trading::feed::deals_request;

use super::i18n::msg;
use super::{App, Message, RightPanel};
use crate::feed::FeedCommand;

/// The docked panel: its first width and limits.
pub const DOCKED: f32 = 460.0;
const DOCKED_MIN: f32 = 320.0;

pub const DIMENSIONS: [Dimension; 8] = [
    Dimension::Symbol,
    Dimension::Direction,
    Dimension::Weekday,
    Dimension::Hour,
    Dimension::Hold,
    Dimension::Setup,
    Dimension::Tag,
    Dimension::Mistake,
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tab {
    #[default]
    Overview,
    Trades,
    Calendar,
    Reports,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Col {
    Closed,
    Symbol,
    Side,
    Lots,
    Held,
    R,
    Net,
    Rating,
    Setup,
    Tags,
    Reviewed,
}

pub const COLUMNS: [Col; 11] =
    [Col::Closed, Col::Symbol, Col::Side, Col::Lots, Col::Held, Col::R, Col::Net, Col::Rating, Col::Setup, Col::Tags, Col::Reviewed];

/// A one-line field of the open trade.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    Sl,
    Tp,
    Setup,
    Tags,
    Mistakes,
}

/// A growing text box.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Area {
    Notes,
    /// Today's plan on the overview.
    TodayPlan,
    Plan,
    Review,
}

/// Whose pictures are meant.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Owner {
    Trade(String),
    Day(String),
}

#[derive(Debug, Clone)]
pub enum JournalMsg {
    Tab(Tab),
    Maximize(bool),
    Close,
    Grab,
    Sync,
    /// The positions or the account changed a moment ago.
    Settled,
    /// A page of deals for the sync with this number.
    Deals(u64, Result<Value, String>),
    Save(u64),
    Search(String),
    Wins(Option<bool>),
    Side(Option<zentra_journal::Direction>),
    Reviewed(Option<bool>),
    Sort(Col),
    Scrolled(f32),
    Select(Option<String>),
    /// Opens a trade from another page; `None` with `true` opens the review queue.
    Open(Option<String>, bool),
    Rate(u8),
    MarkReviewed,
    Field(Field, String),
    Edit(Area, Action),
    ShowOnChart,
    Month(i64),
    Today,
    Day(String),
    AsTable(bool),
    ReportSort(usize, usize),
    EditRules,
    Rule(usize, String),
    SaveRules,
    CancelRules,
    RemoveRules,
    AddPicture(Owner),
    PictureFiles(Owner, Vec<PathBuf>),
    Paste,
    Dropped(PathBuf),
    Thumbnail(String, Vec<u8>),
    OpenPicture(String),
    RemovePicture(Owner, String),
}

/// The charts' drawings, kept until what they show changes.
#[derive(Default)]
pub struct Caches {
    pub curve: canvas::Cache,
    pub bars: canvas::Cache,
    pub hourly: canvas::Cache,
    pub activity: canvas::Cache,
    pub thumbs: BTreeMap<String, canvas::Cache>,
}

impl Caches {
    fn clear(&mut self) {
        for cache in [&mut self.curve, &mut self.bars, &mut self.hourly, &mut self.activity] {
            cache.clear();
        }
    }
}

/// What the pages draw, computed once per change of the trades or the filters.
#[derive(Default)]
pub struct Computed {
    pub stats: JournalStats,
    pub curve: Vec<(i64, f64)>,
    pub day_bars: Vec<DayBar>,
    /// First and last trading day, and how many ended up.
    pub days: (String, String),
    pub green_days: usize,
    pub trading_days: usize,
    pub hourly: Vec<BreakdownRow>,
    pub activity: Option<Activity>,
    pub groups: Vec<Vec<BreakdownRow>>,
    pub month: Option<Month>,
    pub month_stats: JournalStats,
    /// Trades of today and of the chosen day, as indices into the trades.
    pub today: Vec<usize>,
    pub day: Vec<usize>,
    pub day_stats: JournalStats,
    pub day_curve: Vec<(i64, f64)>,
    pub rules: Option<RuleProgress>,
}

struct Sync {
    number: u64,
    account: (i64, String, String),
    from: i64,
    started_at: i64,
    deals: Vec<JournalDeal>,
}

/// The texts being typed for the open trade and day.
#[derive(Default)]
pub struct Fields {
    pub text: [String; 5],
    pub notes: Content,
    pub today_plan: Content,
    today_of: String,
    pub plan: Content,
    pub review: Content,
}

pub struct JournalUi {
    /// Whether there is an account whose trades can be read.
    pub syncs: bool,
    /// The app's data folder.
    pub dir: Option<PathBuf>,
    /// Read on first opening.
    pub journal: Option<Journal>,
    shown_panel: bool,
    pub maximized: bool,
    pub width: f32,
    /// The docked panel's edge is being dragged, and where the pointer last was.
    pub grab: Option<Option<Point>>,
    pub tab: Tab,
    pub account: String,
    pub trades: Vec<JournalTrade>,
    pub data: Computed,
    pub filter: TradeFilter,
    pub sort: (Col, bool),
    /// The filtered, sorted trades as indices.
    pub shown: Vec<usize>,
    /// The longest text of each column, which sizes it.
    pub widest: Vec<String>,
    pub scroll: f32,
    pub selected: Option<String>,
    pub fields: Fields,
    pub month: String,
    pub day: String,
    pub as_table: bool,
    pub report_sort: [(usize, bool); 8],
    pub rules_form: Option<[String; 5]>,
    pub status: String,
    sync: Option<Sync>,
    sync_number: u64,
    seen: Option<(Vec<i64>, String)>,
    save_generation: u64,
    save_waiting: bool,
    save_asked: bool,
    pub save_error: Option<String>,
    pub thumbnails: BTreeMap<String, Vec<u8>>,
    wanted: BTreeSet<String>,
    /// How often the figures were computed, for the tests.
    pub computed: u64,
    pub charts: Caches,
}

impl JournalUi {
    pub fn new(dir: Option<PathBuf>, syncs: bool) -> Self {
        JournalUi {
            syncs,
            dir,
            journal: None,
            shown_panel: false,
            maximized: true,
            width: DOCKED,
            grab: None,
            tab: Tab::Overview,
            account: String::new(),
            trades: Vec::new(),
            data: Computed::default(),
            filter: TradeFilter::default(),
            sort: (Col::Closed, false),
            shown: Vec::new(),
            widest: Vec::new(),
            scroll: 0.0,
            selected: None,
            fields: Fields::default(),
            month: String::new(),
            day: String::new(),
            as_table: false,
            report_sort: [(0, true); 8],
            rules_form: None,
            status: String::new(),
            sync: None,
            sync_number: 0,
            seen: None,
            save_generation: 0,
            save_waiting: false,
            save_asked: false,
            save_error: None,
            thumbnails: BTreeMap::new(),
            wanted: BTreeSet::new(),
            computed: 0,
            charts: Default::default(),
        }
    }

    fn store(&self) -> Option<JournalStore> {
        self.dir.as_ref().map(JournalStore::new)
    }

    /// The saved journal, or on the first start the earlier journal's database.
    fn load(&self) -> Journal {
        let Some(store) = self.store() else { return Journal::load(None, None) };
        match store.read() {
            Ok(Some(text)) => Journal::load(Some(&text), None),
            Ok(None) => match store.read_legacy_sqlite() {
                Ok(dump) => Journal::load(None, dump.map(|d| d.to_string()).as_deref()),
                Err(e) => Journal::failed(e),
            },
            Err(e) => Journal::failed(e),
        }
    }

    /// Writes what changed. A journal that could not be read is never written.
    pub fn save_now(&mut self) -> bool {
        let store = self.store();
        let Some(journal) = &mut self.journal else { return true };
        let Some(store) = store else { return true };
        let Some(text) = journal.take_save() else { return true };
        match store.write(&text) {
            Ok(()) => {
                self.save_error = None;
                true
            }
            Err(e) => {
                journal.save_failed();
                self.save_error = Some(format!("{}: {e}", msg("journal.save.failed", "The journal could not be saved")));
                false
            }
        }
    }

    pub fn error(&self) -> Option<&str> {
        self.journal.as_ref().and_then(Journal::error)
    }

    pub fn account_data(&self) -> Option<&zentra_journal::JournalAccount> {
        self.journal.as_ref()?.data().accounts.get(&self.account)
    }

    pub fn rules(&self) -> Option<&PropRules> {
        self.account_data()?.rules.as_ref()
    }

    pub fn trade(&self, key: &str) -> Option<&JournalTrade> {
        self.trades.iter().find(|t| t.key == key)
    }

    pub fn open_trade(&self) -> Option<&JournalTrade> {
        self.trade(self.selected.as_deref()?)
    }

    /// `1000001 · Fixture-Demo`, with the trader's own name in front.
    pub fn who(&self) -> String {
        self.account_data().map_or(String::new(), |a| {
            let alias = a.alias.as_deref().filter(|a| !a.is_empty()).map_or(String::new(), |a| format!("{a} · "));
            format!("{alias}{} · {}", a.login, a.server)
        })
    }

    pub fn shots(&self, owner: &Owner) -> &[zentra_journal::Shot] {
        let Some(data) = self.journal.as_ref().map(Journal::data) else { return &[] };
        match owner {
            Owner::Trade(key) => data.trades.get(key).and_then(|n| n.shots.as_deref()),
            Owner::Day(day) => data.days.get(day).and_then(|n| n.shots.as_deref()),
        }
        .unwrap_or_default()
    }

    /// Rebuilds the trades from the deals: after a load or a sync.
    fn rebuild(&mut self, zone: Zone, now: i64) {
        self.trades = self.journal.as_ref().map_or(Vec::new(), |j| account_trades(j.data(), &self.account));
        if self.selected.as_ref().is_some_and(|k| self.trade(k).is_none()) {
            self.selected = None;
        }
        self.compute(zone, now);
    }

    /// Every figure of every page, from the trades as they are.
    pub fn compute(&mut self, zone: Zone, now: i64) {
        self.computed += 1;
        let trades = &self.trades;
        let mut days = daily_summary(trades, zone);
        days.sort_by(|a, b| a.0.cmp(&b.0));
        let data = &mut self.data;
        data.stats = journal_stats(trades, zone);
        data.curve = equity_curve(trades);
        data.day_bars = pages::day_bars(trades, zone);
        data.days = (days.first().map_or(String::new(), |d| d.0.clone()), days.last().map_or(String::new(), |d| d.0.clone()));
        data.green_days = days.iter().filter(|d| d.1.net > 0.0).count();
        data.trading_days = days.len();
        data.hourly = breakdown(trades, Dimension::Hour, zone);
        data.activity = Some(pages::build_activity(trades, now, 53, zone));
        data.groups = DIMENSIONS.iter().map(|by| breakdown(trades, *by, zone)).collect();
        self.compute_month(zone);
        self.compute_day(zone, now);
        self.filter_trades(zone);
        self.charts.clear();
    }

    fn compute_month(&mut self, zone: Zone) {
        let Some(journal) = &self.journal else { return };
        let month = pages::calendar_month(journal.data(), &self.trades, &self.month, zone);
        self.data.month_stats = journal_stats(&month.trades, zone);
        self.data.month = Some(month);
    }

    fn compute_day(&mut self, zone: Zone, now: i64) {
        let today = day_key(now, zone);
        let on = |key: &str| -> Vec<usize> {
            let number = time::parse_date_key(key);
            (0..self.trades.len()).filter(|&i| Some(time::local_day(self.trades[i].closed_at, zone)) == number).collect()
        };
        let (mine, today) = (on(&self.day), on(&today));
        let picked: Vec<JournalTrade> = mine.iter().map(|&i| self.trades[i].clone()).collect();
        self.data.day_stats = journal_stats(&picked, zone);
        self.data.day_curve = equity_curve(&picked);
        self.data.day = mine;
        self.data.today = today;
        self.data.rules = self.rules().map(|r| rule_progress(r, &self.trades, now, zone));
        self.charts.clear();
    }

    /// The rows of the Trades table.
    pub fn filter_trades(&mut self, zone: Zone) {
        let trades = &self.trades;
        let filter = &self.filter;
        let mut shown: Vec<usize> = (0..trades.len()).filter(|&i| filter.matches(&trades[i])).collect();
        let (col, ascending) = self.sort;
        shown.sort_by(|&a, &b| {
            let (a, b) = (&trades[a], &trades[b]);
            let number = |t: &JournalTrade| match col {
                Col::Closed => t.closed_at as f64,
                Col::Lots => t.volume,
                Col::Held => (t.closed_at - t.opened_at) as f64,
                Col::R => t.r.unwrap_or(0.0),
                Col::Net => t.net,
                Col::Rating => t.note.rating.unwrap_or(0.0),
                Col::Reviewed => f64::from(u8::from(t.note.is_reviewed())),
                _ => 0.0,
            };
            let order = match col {
                Col::Symbol => a.symbol.cmp(&b.symbol),
                Col::Side => a.direction.label().cmp(b.direction.label()),
                Col::Setup => a.note.setup.cmp(&b.note.setup),
                Col::Tags => tags(a).cmp(&tags(b)),
                _ => number(a).total_cmp(&number(b)),
            };
            if ascending { order } else { order.reverse() }
        });
        let mut widest = vec![String::new(); COLUMNS.len()];
        let mut most = [0usize; COLUMNS.len()];
        for &i in &shown {
            let t = &trades[i];
            // Only the free texts differ much in length; the rest is bounded by the formats.
            for (c, col) in COLUMNS.iter().enumerate() {
                if matches!(col, Col::Closed | Col::Side | Col::Held) && most[c] >= 14 {
                    continue;
                }
                let text = cell(t, *col, zone);
                let length = text.chars().count();
                if length > most[c] {
                    (most[c], widest[c]) = (length, text);
                }
            }
        }
        self.widest = widest;
        self.shown = shown;
    }
}

fn tags(t: &JournalTrade) -> String {
    let note = &t.note;
    note.tags.iter().chain(&note.mistakes).flatten().cloned().collect::<Vec<_>>().join(", ")
}

/// What the table writes in one cell.
pub fn cell(t: &JournalTrade, col: Col, zone: Zone) -> String {
    match col {
        Col::Closed => fmt::when(t.closed_at, zone),
        Col::Symbol => t.symbol.clone(),
        Col::Side => t.direction.label().to_string(),
        Col::Lots => fmt::price(Some(t.volume)),
        Col::Held => fmt::duration(Some((t.closed_at - t.opened_at) as f64)),
        Col::R => fmt::rr(t.r, false),
        Col::Net => fmt::signed(t.net),
        Col::Rating => "★".repeat(t.note.rating.unwrap_or(0.0).clamp(0.0, 5.0) as usize),
        Col::Setup => t.note.setup.clone().unwrap_or_default(),
        Col::Tags => tags(t),
        Col::Reviewed => if t.note.is_reviewed() { "✓".into() } else { String::new() },
    }
}

/// The reference pictures were taken seven hours east of UTC.
fn reference_zone(_: i64) -> i64 {
    7 * time::HOUR
}

/// A hidden PowerShell for what Windows offers and the app has no crate for. Paths go through the
/// environment, never into the script.
fn powershell(script: &str, env: &[(&str, &Path)]) -> Option<Vec<u8>> {
    let mut command = std::process::Command::new("powershell");
    command.args(["-NoProfile", "-NonInteractive", "-STA", "-Command", script]);
    for (name, value) in env {
        command.env(name, value);
    }
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut command, 0x0800_0000);
    let out = command.output().ok()?;
    out.status.success().then_some(out.stdout)
}

fn pick_files() -> Vec<PathBuf> {
    const SCRIPT: &str = "Add-Type -AssemblyName System.Windows.Forms; [Console]::OutputEncoding=[Text.Encoding]::UTF8; \
        $d = New-Object Windows.Forms.OpenFileDialog; $d.Filter = 'Pictures|*.png;*.jpg;*.jpeg;*.gif;*.webp'; $d.Multiselect = $true; \
        if ($d.ShowDialog() -eq 'OK') { $d.FileNames }";
    let out = powershell(SCRIPT, &[]).unwrap_or_default();
    String::from_utf8_lossy(&out).lines().filter(|l| !l.is_empty()).map(PathBuf::from).collect()
}

fn clipboard_picture() -> Vec<PathBuf> {
    let file = std::env::temp_dir().join(format!("zentra-paste-{}.png", std::process::id()));
    const SCRIPT: &str = "Add-Type -AssemblyName System.Windows.Forms,System.Drawing; $i = [Windows.Forms.Clipboard]::GetImage(); \
        if ($i) { $i.Save($env:ZJ_OUT, [Drawing.Imaging.ImageFormat]::Png) }";
    let _ = std::fs::remove_file(&file);
    powershell(SCRIPT, &[("ZJ_OUT", &file)]);
    if file.exists() { vec![file] } else { Vec::new() }
}

/// The picture scaled to 96 x 64, as red, green, blue bytes.
fn thumbnail(file: &Path) -> Vec<u8> {
    const SCRIPT: &str = "Add-Type -AssemblyName System.Drawing; $i = [Drawing.Image]::FromFile($env:ZJ_FILE); \
        $b = New-Object Drawing.Bitmap 96,64; $g = [Drawing.Graphics]::FromImage($b); $g.DrawImage($i, 0, 0, 96, 64); \
        $o = New-Object byte[] 18432; $n = 0; foreach ($y in 0..63) { foreach ($x in 0..95) { $c = $b.GetPixel($x, $y); \
        $o[$n] = $c.R; $o[$n+1] = $c.G; $o[$n+2] = $c.B; $n += 3 } }; [Console]::OpenStandardOutput().Write($o, 0, $o.Length)";
    powershell(SCRIPT, &[("ZJ_FILE", file)]).unwrap_or_default()
}

fn background<T>(work: impl FnOnce() -> T + Send + 'static, then: impl Fn(T) -> JournalMsg + Send + 'static) -> Task<Message>
where
    T: Default + Send + 'static,
{
    Task::perform(async move { tokio::task::spawn_blocking(work).await.unwrap_or_default() }, move |v| Message::Journal(then(v)))
}

impl App {
    /// Whether the Journal lies over the charts.
    pub fn journal_covers(&self) -> bool {
        self.right_panel == RightPanel::Journal && self.journal.maximized && !self.home()
    }

    /// The computer's time zone; the reference pictures bring their own.
    pub fn journal_zone(&self) -> Zone {
        if self.trading.fixed_clock() { reference_zone } else { zentra_backend::local_time::offset_ms }
    }

    /// The account the terminal is logged in to; a demo run has the made-up one.
    fn journal_account(&self) -> Option<(i64, String, String)> {
        if self.trading.has_fake() || self.feed_connected {
            let a = &self.trading.feed.snapshot.as_ref()?.account;
            return Some((a.login, a.server.clone(), a.currency.clone()));
        }
        if !self.demo {
            return None;
        }
        let a = &super::reference::fixture()["snapshot"]["account"];
        Some((a["login"].as_i64()?, a["server"].as_str()?.into(), a["currency"].as_str()?.into()))
    }

    /// Runs after every message: opening, the terminal's changes and saving.
    pub(super) fn journal_after(&mut self) -> Task<Message> {
        let mut tasks = Vec::new();
        let open = self.right_panel == RightPanel::Journal;
        if open && !self.journal.shown_panel {
            self.journal.shown_panel = true;
            self.journal.maximized = true;
            self.journal_load();
            tasks.push(self.journal_sync());
        }
        self.journal.shown_panel = open;
        if open && let Some(snapshot) = &self.trading.feed.snapshot {
            let now = (snapshot.positions.iter().map(|p| p.ticket).collect::<Vec<_>>(), snapshot.account.key());
            if self.journal.seen.as_ref() != Some(&now) {
                // A position that closes or opens writes deals: read them once they settle.
                if self.journal.seen.replace(now).is_some() {
                    tasks.push(Task::perform(async { tokio::time::sleep(Duration::from_millis(pages::SETTLE_MS as u64)).await }, |()| {
                        Message::Journal(JournalMsg::Settled)
                    }));
                }
            }
        }
        if open {
            tasks.extend(self.journal_thumbnails());
        }
        if self.journal.save_asked {
            self.journal.save_asked = false;
            // One save waits at a time: typing must not push it away.
            if !self.journal.save_waiting {
                tasks.push(self.journal_schedule(SAVE_DELAY_MS as u64));
            }
        }
        Task::batch(tasks)
    }

    fn journal_schedule(&mut self, after: u64) -> Task<Message> {
        self.journal.save_waiting = true;
        self.journal.save_generation += 1;
        let number = self.journal.save_generation;
        Task::perform(async move { tokio::time::sleep(Duration::from_millis(after)).await }, move |()| {
            Message::Journal(JournalMsg::Save(number))
        })
    }

    fn journal_thumbnails(&mut self) -> Vec<Task<Message>> {
        let Some(dir) = self.journal.dir.clone() else { return Vec::new() };
        let mut owners = vec![Owner::Day(self.journal.day.clone())];
        owners.extend(self.journal.selected.clone().map(Owner::Trade));
        let mut tasks = Vec::new();
        let files: Vec<String> = owners.iter().flat_map(|o| self.journal.shots(o)).map(|s| s.file.clone()).collect();
        for file in files {
            // A name from the file must stay inside the pictures' folder.
            let plain = file.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '.')) && !file.starts_with('.');
            if !plain || !self.journal.wanted.insert(file.clone()) {
                continue;
            }
            let path = dir.join("journal").join("shots").join(&file);
            tasks.push(background(move || thumbnail(&path), move |bytes| JournalMsg::Thumbnail(file.clone(), bytes)));
        }
        tasks
    }

    /// Reads the journal once, and settles which account it shows.
    pub fn journal_load(&mut self) {
        let (zone, now) = (self.journal_zone(), self.trading.now());
        if self.journal.journal.is_none() {
            self.journal.journal = Some(self.journal.load());
            self.journal.day = day_key(now, zone);
            self.journal.month = self.journal.day.get(..7).unwrap_or_default().to_string();
            // A journal brought over from the earlier one is written once.
            self.journal.save_now();
            self.journal_follow(true);
        }
    }

    fn journal_follow(&mut self, rebuild: bool) {
        let connected = self.journal_account().map(|a| zentra_journal::account_key(a.0, &a.1));
        let ui = &mut self.journal;
        let next = ui.journal.as_ref().and_then(|j| j.followed(connected.as_deref())).unwrap_or_default().to_string();
        let moved = next != ui.account;
        if moved {
            ui.account = next;
            ui.selected = None;
            ui.rules_form = None;
        }
        if moved || rebuild {
            let (zone, now) = (self.journal_zone(), self.trading.now());
            self.journal.rebuild(zone, now);
            self.journal_fill();
        }
    }

    /// Fills the text boxes from the saved journal for the open trade and the chosen day.
    fn journal_fill(&mut self) {
        let (zone, now) = (self.journal_zone(), self.trading.now());
        let ui = &mut self.journal;
        let note = ui.open_trade().map(|t| {
            let level = |v: Option<f64>| v.map_or("0".to_string(), |v| v.to_string());
            let list = |l: &Option<Vec<String>>| l.clone().unwrap_or_default().join(", ");
            let n = &t.note;
            (
                [level(t.sl), level(t.tp), n.setup.clone().unwrap_or_default(), list(&n.tags), list(&n.mistakes)],
                n.notes.clone().unwrap_or_default(),
            )
        });
        let (text, notes) = note.unwrap_or_default();
        ui.fields.text = text;
        ui.fields.notes = Content::with_text(&notes);
        let Some(journal) = &ui.journal else { return };
        let today = day_key(now, zone);
        let plan = |d: &str| journal.data().days.get(d).and_then(|n| n.plan.clone()).unwrap_or_default();
        ui.fields.today_plan = Content::with_text(&plan(&today));
        ui.fields.today_of = today;
        ui.fields.plan = Content::with_text(&plan(&ui.day));
        ui.fields.review = Content::with_text(&journal.data().days.get(&ui.day).and_then(|n| n.note.clone()).unwrap_or_default());
    }

    fn journal_sync(&mut self) -> Task<Message> {
        if !self.platform.trades() || self.journal.sync.is_some() || self.journal.error().is_some() {
            return Task::none();
        }
        let Some(account) = self.journal_account() else {
            self.journal.status = msg("journal.sync.offline", pages::NOT_CONNECTED).into();
            return Task::none();
        };
        let Some(journal) = &self.journal.journal else { return Task::none() };
        let from = journal.sync_from(&SyncAccount { login: account.0, server: &account.1, currency: &account.2 });
        self.journal.sync_number += 1;
        let number = self.journal.sync_number;
        self.journal.status = msg("journal.sync.running", "Syncing…").into();
        self.journal.sync = Some(Sync { number, account, from, started_at: self.trading.now(), deals: Vec::new() });
        self.journal_ask(0)
    }

    fn journal_ask(&mut self, offset: usize) -> Task<Message> {
        let Some(sync) = &self.journal.sync else { return Task::none() };
        let (number, request) = (sync.number, deals_request(0, sync.from, offset));
        if let Some(reply) = self.trading.fake_read(&request) {
            return self.journal_page(number, reply);
        }
        if !self.feed_connected && self.demo {
            return self.journal_page(number, Ok(super::reference::read(&request)));
        }
        let Some(tx) = &self.feed_tx else {
            return self.journal_page(number, Err(msg("journal.sync.offline", pages::NOT_CONNECTED).into()));
        };
        let _ = tx.send(FeedCommand::JournalDeals { number, request });
        Task::none()
    }

    fn journal_page(&mut self, number: u64, reply: Result<Value, String>) -> Task<Message> {
        let Some(sync) = self.journal.sync.as_mut().filter(|s| s.number == number) else { return Task::none() };
        let page = reply.and_then(|data| {
            let deals: Vec<JournalDeal> = serde_json::from_value(data["deals"].clone()).map_err(|e| e.to_string())?;
            Ok((deals, data["total"].as_u64().unwrap_or(0) as usize))
        });
        let (deals, total) = match page {
            Ok(page) => page,
            Err(e) => {
                self.journal.sync = None;
                self.journal.status = e;
                return Task::none();
            }
        };
        let more = !deals.is_empty();
        sync.deals.extend(deals);
        if more && sync.deals.len() < total {
            let offset = sync.deals.len();
            return self.journal_ask(offset);
        }
        let Some(sync) = self.journal.sync.take() else { return Task::none() };
        let Some(journal) = &mut self.journal.journal else { return Task::none() };
        let (login, server, currency) = &sync.account;
        let added = journal.sync(&SyncAccount { login: *login, server, currency }, &sync.deals, sync.started_at);
        let at = if self.trading.fixed_clock() { "12:45".to_string() } else { fmt::clock(self.trading.now(), self.journal_zone()) };
        self.journal.status = synced(&at, added);
        self.journal.save_asked = true;
        self.journal_follow(true);
        Task::none()
    }

    /// Changes the open trade's note, and saves.
    fn journal_note(&mut self, change: impl FnOnce(&mut zentra_journal::TradeNote)) {
        let (zone, now) = (self.journal_zone(), self.trading.now());
        let ui = &mut self.journal;
        let (Some(journal), Some(key)) = (&mut ui.journal, ui.selected.clone()) else { return };
        journal.update_trade(&key, change);
        ui.save_asked = true;
        let note = journal.data().trades.get(&key).cloned().unwrap_or_default();
        let Some(trade) = ui.trades.iter_mut().find(|t| t.key == key) else { return };
        let before = (trade.r, trade.note.is_reviewed(), trade.note.tags.clone(), trade.note.mistakes.clone(), trade.note.setup.clone(), trade.note.rating);
        trade.set_note(note);
        let after = (trade.r, trade.note.is_reviewed(), trade.note.tags.clone(), trade.note.mistakes.clone(), trade.note.setup.clone(), trade.note.rating);
        // Typed notes change no figure; the rows stay where they are while the trader types.
        if before != after {
            let rows = std::mem::take(&mut ui.shown);
            ui.compute(zone, now);
            ui.shown = rows;
        }
    }

    fn journal_owner(&mut self, owner: &Owner, change: impl FnOnce(&mut Vec<zentra_journal::Shot>)) {
        let Some(journal) = &mut self.journal.journal else { return };
        let edit = |shots: &mut Option<Vec<zentra_journal::Shot>>| {
            let mut list = shots.take().unwrap_or_default();
            change(&mut list);
            *shots = (!list.is_empty()).then_some(list);
        };
        match owner {
            Owner::Trade(key) => {
                journal.update_trade(key, |n| edit(&mut n.shots));
                let note = journal.data().trades.get(key).cloned().unwrap_or_default();
                if let Some(t) = self.journal.trades.iter_mut().find(|t| &t.key == key) {
                    t.set_note(note);
                }
            }
            Owner::Day(day) => journal.update_day(day, |n| edit(&mut n.shots)),
        }
        self.journal.save_now();
        let zone = self.journal_zone();
        self.journal.compute_month(zone);
    }

    /// The pictures that belong to what is on screen.
    fn journal_picture_owner(&self) -> Option<Owner> {
        match self.journal.tab {
            Tab::Trades => self.journal.selected.clone().map(Owner::Trade),
            Tab::Calendar => Some(Owner::Day(self.journal.day.clone())),
            _ => None,
        }
    }

    pub(super) fn update_journal(&mut self, message: JournalMsg) -> Task<Message> {
        let (zone, now) = (self.journal_zone(), self.trading.now());
        match message {
            JournalMsg::Tab(tab) => {
                self.journal.tab = tab;
                self.journal.scroll = 0.0;
                if tab == Tab::Overview {
                    self.journal_fill();
                }
            }
            JournalMsg::Maximize(on) => self.journal.maximized = on,
            JournalMsg::Close => {
                self.right_panel = RightPanel::None;
                self.journal.save_now();
            }
            JournalMsg::Grab => self.journal.grab = Some(None),
            JournalMsg::Sync | JournalMsg::Settled => {
                self.journal_follow(false);
                return self.journal_sync();
            }
            JournalMsg::Deals(number, reply) => return self.journal_page(number, reply),
            JournalMsg::Save(number) => {
                if number == self.journal.save_generation {
                    self.journal.save_waiting = false;
                    if !self.journal.save_now() {
                        return self.journal_schedule(5_000);
                    }
                }
            }
            JournalMsg::Search(query) => {
                self.journal.filter.query = query;
                self.journal_refilter(zone);
            }
            JournalMsg::Wins(wins) => {
                self.journal.filter.wins = wins;
                self.journal_refilter(zone);
            }
            JournalMsg::Side(side) => {
                self.journal.filter.side = side;
                self.journal_refilter(zone);
            }
            JournalMsg::Reviewed(reviewed) => {
                self.journal.filter.reviewed = reviewed;
                self.journal_refilter(zone);
            }
            JournalMsg::Sort(col) => {
                let ui = &mut self.journal;
                ui.sort = (col, if ui.sort.0 == col { !ui.sort.1 } else { true });
                ui.filter_trades(zone);
            }
            JournalMsg::Scrolled(y) => self.journal.scroll = y,
            JournalMsg::Select(key) => {
                self.journal.selected = key;
                self.journal_fill();
            }
            JournalMsg::Open(key, review) => {
                self.journal.tab = Tab::Trades;
                if review {
                    self.journal.filter.reviewed = Some(false);
                }
                self.journal_refilter(zone);
                let first = || self.journal.shown.first().map(|&i| self.journal.trades[i].key.clone());
                self.journal.selected = key.or_else(first);
                self.journal_fill();
            }
            JournalMsg::Rate(stars) => {
                self.journal_note(|n| n.rating = if n.rating == Some(f64::from(stars)) { None } else { Some(f64::from(stars)) });
                self.journal.save_now();
            }
            JournalMsg::MarkReviewed => {
                let Some(t) = self.journal.open_trade() else { return Task::none() };
                let (key, done) = (t.key.clone(), !t.note.is_reviewed());
                self.journal_note(|n| n.reviewed = done.then_some(true));
                self.journal.save_now();
                // Reviewing from the review queue moves on to the next trade still to review.
                if done && self.journal.filter.reviewed == Some(false) {
                    self.journal.filter_trades(zone);
                    self.journal.selected = self.journal.shown.iter().map(|&i| &self.journal.trades[i].key).find(|k| **k != key).cloned();
                    self.journal_fill();
                }
            }
            JournalMsg::Field(field, value) => {
                self.journal.fields.text[field as usize] = value.clone();
                let level = || value.trim().replace(',', "").parse::<f64>().ok().filter(|v| *v > 0.0 && v.is_finite());
                let text = || Some(value.trim().to_string()).filter(|v| !v.is_empty());
                self.journal_note(|n| match field {
                    Field::Sl => n.sl = level(),
                    Field::Tp => n.tp = level(),
                    Field::Setup => n.setup = text(),
                    Field::Tags => n.tags = pages::clean_list(&value),
                    Field::Mistakes => n.mistakes = pages::clean_list(&value),
                });
            }
            JournalMsg::Edit(area, action) => self.journal_edit(area, action),
            JournalMsg::ShowOnChart => self.journal_show_on_chart(),
            JournalMsg::Month(by) => {
                if let Some(month) = pages::shift_month(&self.journal.month, by) {
                    self.journal.month = month;
                    self.journal.compute_month(zone);
                }
            }
            JournalMsg::Today | JournalMsg::Day(_) => {
                if let JournalMsg::Day(day) = message {
                    self.journal.day = day;
                } else {
                    self.journal.day = day_key(now, zone);
                    self.journal.month = self.journal.day.get(..7).unwrap_or_default().to_string();
                    self.journal.compute_month(zone);
                }
                self.journal.compute_day(zone, now);
                self.journal_fill();
            }
            JournalMsg::AsTable(on) => self.journal.as_table = on,
            JournalMsg::ReportSort(group, column) => {
                if let Some(sort) = self.journal.report_sort.get_mut(group) {
                    // 0 keeps the report's own order.
                    *sort = (column + 1, if sort.0 == column + 1 { !sort.1 } else { true });
                }
            }
            JournalMsg::EditRules => {
                let r = self.journal.rules().cloned().unwrap_or_default();
                let values = [r.start_balance, r.profit_target, r.max_loss, r.daily_loss, r.max_trades.unwrap_or(0.0)];
                self.journal.rules_form = Some(values.map(|v| v.to_string()));
            }
            JournalMsg::Rule(i, value) => {
                if let Some(field) = self.journal.rules_form.as_mut().and_then(|f| f.get_mut(i)) {
                    *field = value;
                }
            }
            JournalMsg::CancelRules => self.journal.rules_form = None,
            JournalMsg::SaveRules | JournalMsg::RemoveRules => {
                let save = matches!(message, JournalMsg::SaveRules);
                let Some(form) = self.journal.rules_form.take() else { return Task::none() };
                let n = |i: usize| form[i].trim().replace(',', "").parse::<f64>().ok().filter(|v| v.is_finite() && *v > 0.0).unwrap_or(0.0);
                let ui = &mut self.journal;
                if let Some(journal) = &mut ui.journal {
                    journal.update(|d| {
                        let Some(account) = d.accounts.get_mut(&ui.account) else { return };
                        account.rules = save.then(|| {
                            let mut rules = account.rules.take().unwrap_or_default();
                            (rules.start_balance, rules.profit_target, rules.max_loss, rules.daily_loss) = (n(0), n(1), n(2), n(3));
                            rules.max_trades = Some(n(4).floor());
                            rules
                        });
                    });
                }
                ui.save_now();
                ui.compute_day(zone, now);
            }
            JournalMsg::AddPicture(owner) => {
                if self.journal.dir.is_none() {
                    self.journal.status = msg("journal.picture.demo", "A demo run keeps no pictures.").into();
                    return Task::none();
                }
                return background(pick_files, move |files| JournalMsg::PictureFiles(owner.clone(), files));
            }
            JournalMsg::Paste => {
                if let Some(owner) = self.journal_picture_owner().filter(|_| self.journal.dir.is_some()) {
                    return background(clipboard_picture, move |files| JournalMsg::PictureFiles(owner.clone(), files));
                }
            }
            JournalMsg::Dropped(path) => {
                if let Some(owner) = self.journal_picture_owner() {
                    return self.update_journal(JournalMsg::PictureFiles(owner, vec![path]));
                }
            }
            JournalMsg::PictureFiles(owner, files) => self.journal_add_pictures(&owner, &files),
            JournalMsg::Thumbnail(file, bytes) => {
                self.journal.charts.thumbs.insert(file.clone(), canvas::Cache::new());
                self.journal.thumbnails.insert(file, bytes);
            }
            JournalMsg::OpenPicture(file) => {
                let plain = !file.contains(['/', '\\']) && !file.starts_with('.');
                if let Some(dir) = self.journal.dir.as_ref().filter(|_| plain) {
                    let _ = std::process::Command::new("explorer").arg(dir.join("journal").join("shots").join(file)).spawn();
                }
            }
            JournalMsg::RemovePicture(owner, file) => {
                self.journal_owner(&owner, |shots| shots.retain(|s| s.file != file));
                // The file goes only once the journal no longer names it on disk.
                if let Some(store) = self.journal.store().filter(|_| self.journal.save_error.is_none()) {
                    let _ = store.remove_shot(&file);
                }
            }
        }
        Task::none()
    }

    fn journal_refilter(&mut self, zone: Zone) {
        self.journal.scroll = 0.0;
        self.journal.filter_trades(zone);
    }

    fn journal_add_pictures(&mut self, owner: &Owner, files: &[PathBuf]) {
        let Some(store) = self.journal.store().filter(|_| self.journal.error().is_none()) else { return };
        let mut added = Vec::new();
        for path in files {
            let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
            if !["png", "jpg", "jpeg", "gif", "webp"].contains(&ext.as_str()) {
                continue;
            }
            match std::fs::read(path).map_err(|e| e.to_string()).and_then(|bytes| store.save_shot(&ext, &bytes)) {
                Ok(file) => {
                    let name = path.file_name().map_or_else(|| file.clone(), |n| n.to_string_lossy().into_owned());
                    added.push(zentra_journal::Shot { file, name, ..Default::default() });
                }
                Err(e) => self.journal.status = format!("{}: {e}", msg("journal.picture.failed", "The picture could not be saved")),
            }
        }
        if !added.is_empty() {
            self.journal_owner(owner, |shots| shots.extend(added));
        }
    }

    fn journal_edit(&mut self, area: Area, action: Action) {
        let edits = action.is_edit();
        let fields = &mut self.journal.fields;
        let content = match area {
            Area::Notes => &mut fields.notes,
            Area::TodayPlan => &mut fields.today_plan,
            Area::Plan => &mut fields.plan,
            Area::Review => &mut fields.review,
        };
        content.perform(action);
        let text = Some(content.text().trim_end_matches('\n').to_string()).filter(|t| !t.is_empty());
        if !edits || self.journal.error().is_some() {
            return;
        }
        if area == Area::Notes {
            self.journal_note(|n| n.notes = text);
            return;
        }
        let day = if area == Area::TodayPlan { self.journal.fields.today_of.clone() } else { self.journal.day.clone() };
        let Some(journal) = &mut self.journal.journal else { return };
        journal.update_day(&day, |n| if area == Area::Review { n.note = text } else { n.plan = text });
        self.journal.save_asked = true;
        let zone = self.journal_zone();
        self.journal.compute_month(zone);
    }

    /// Docks the Journal and puts the open trade's market and times on the chart.
    fn journal_show_on_chart(&mut self) {
        let Some(t) = self.journal.open_trade() else { return };
        let pad = ((t.closed_at - t.opened_at) as f64 * 1.5).max(30.0 * 60_000.0) as i64;
        let (symbol, from, to) = (t.symbol.clone(), t.opened_at - pad, t.closed_at + pad);
        self.journal.maximized = false;
        self.select_symbol(&symbol);
        self.journal_range = Some((symbol, from, to));
    }

    /// Scrolls the chart to the asked times once it shows that market's bars.
    pub(super) fn journal_apply_range(&mut self) {
        let Some((symbol, from, to)) = self.journal_range.clone() else { return };
        let cell = &mut self.cells.get_mut(&self.active);
        let Some(cell) = cell else { return };
        let bars = cell.engine.display_bars_ref();
        // The trader went to another market: the asked times are not for it.
        if cell.want.0 != symbol {
            self.journal_range = None;
            return;
        }
        if cell.engine.symbol.ticker != symbol || bars.is_empty() || cell.pending_load.is_some() {
            return;
        }
        let first = bars.partition_point(|b| b.time_ms < from);
        let last = bars.partition_point(|b| b.time_ms <= to);
        let shown = (last.saturating_sub(first)).max(20) as f64;
        let behind = (bars.len() - last) as f64;
        cell.view_state.stop();
        cell.engine.time_scale.bar_spacing = f64::from(cell.last_plot_width) / shown;
        cell.engine.time_scale.right_offset = -behind;
        cell.refit();
        self.journal_range = None;
    }

    pub(super) fn journal_drag(&mut self, window: iced::window::Id, at: Point) {
        let width = self.sizes.get(&window).map_or(1440.0, |s| s.width);
        if let Some(last) = &mut self.journal.grab {
            if let Some(last) = *last {
                self.journal.width = (self.journal.width - (at.x - last.x)).clamp(DOCKED_MIN, (width - 300.0).max(DOCKED_MIN));
            }
            *last = Some(at);
        }
    }
}

fn synced(at: &str, added: usize) -> String {
    let new = match added {
        0 => String::new(),
        1 => format!(" · {}", msg("journal.sync.one", "1 new deal")),
        n => format!(" · {}", msg("journal.sync.many", "{} new deals").replace("{}", &n.to_string())),
    };
    format!("{}{new}", msg("journal.sync.at", "Synced {}").replace("{}", at))
}

/// Pictures dropped on the window.
pub fn window_event(event: iced::Event, _: iced::event::Status, _: iced::window::Id) -> Option<Message> {
    match event {
        iced::Event::Window(iced::window::Event::FileDropped(path)) => Some(Message::Journal(JournalMsg::Dropped(path))),
        _ => None,
    }
}
