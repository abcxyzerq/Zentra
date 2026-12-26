use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::ops::{Deref, DerefMut};
use std::path::PathBuf;
use std::time::{Duration, Instant};

use iced::window;
use iced::{Point, Size, Subscription, Task, Theme};
use serde_json::{Value, json};
use tokio::sync::mpsc;
use zentra_backend::mt5_client::{FeedBar, FeedSymbol};
use zentra_chart::{ChartInteraction, ChartPalette, CrosshairState, apply_interaction};
use zentra_core::{ChartType, Ohlcv, PriceScaleMode, SymbolInfo, normalize_timeframe};
use zentra_drawings::{Input, Settings};
use drawing_app::MAGNIFIER;
use window_frame::FrameMsg;
use zentra_workspace::platform::Platform;
use self::platform_app::Dirs;
use zentra_workspace::app::App as Doc;
use zentra_workspace::grid::{Axis, LayoutId};
use zentra_workspace::shortcuts::Shortcuts;
use zentra_workspace::wheel::Wheel;
use zentra_workspace::workspace::{SyncLink, Workspace};

/// Where a chart keeps the symbol that Demo Mode replaced.
const BEFORE_DEMO: &str = "beforeDemo";
/// Live candles are drawn at most 30 times a second.
const MIN_LIVE_INTERVAL: Duration = Duration::from_millis(33);

#[derive(Debug, Clone, Default)]
pub struct LaunchOptions {
    pub demo: bool,
    pub chart_type: Option<ChartType>,
    pub crosshair: bool,
    pub screenshot_path: Option<PathBuf>,
    pub demo_drawings: bool,
    /// With `demo_reference`: a drawing of this tool at the reference pictures' clicks.
    pub demo_tool: Option<String>,
    /// Grid shown at start of a demo run.
    pub demo_layout: Option<String>,
    pub language: Option<String>,
    pub light: bool,
    /// A theme id in place of the saved one.
    pub theme: Option<String>,
    /// Chart settings of a demo run, as JSON: `{"background": "#e6e6e6"}`.
    pub demo_look: Option<String>,
    /// The in-process terminal of a demo run.
    pub demo_trade: bool,
    pub demo_fail: Option<String>,
    /// The data of the reference pictures.
    pub demo_reference: bool,
    /// With `demo_reference`: a folder with `presets/` of today's app and a `fixture.json`, shown
    /// through the import. Only the import's own `native/` folder inside it is written.
    pub demo_old: Option<PathBuf>,
    /// Pointer moves over the demo chart in window pixels: `h:x,y` hovers, `c:x,y` clicks,
    /// `d:x,y,x,y` drags and holds; several apart by `;`.
    pub demo_at: Option<String>,
    /// Measures frames; see `bench`.
    pub demo_bench: bool,
    /// In place of the saved platform, for this run only.
    pub platform: Option<Platform>,
    /// Started by a Zentra that is ending to change its platform.
    pub after_switch: bool,
    /// The screen opened for a reference picture.
    pub open: Option<String>,
}

use crate::demo_data::{DEMO_SYMBOLS, demo_symbol_info, find_demo_spec, generate_demo_bars};
use crate::feed::{FeedCommand, FeedEvent};
use crate::mt5_sub::mt5_subscription;
use crate::theme::zentra_theme;
#[path = "crash.rs"]
pub mod crash;

// Explicit paths: the integration tests include this file by path.
#[path = "bench.rs"]
mod bench;
#[path = "agent_app.rs"]
pub mod agent_app;
#[path = "chart_acts.rs"]
pub mod chart_acts;
#[path = "tabs_app.rs"]
pub mod tabs_app;
#[path = "app_menus.rs"]
mod app_menus;
#[path = "cell.rs"]
pub mod cell;
#[path = "undo.rs"]
mod undo;
#[path = "swap.rs"]
pub mod swap;
#[path = "curl.rs"]
pub mod curl;
#[path = "dialogs.rs"]
pub mod dialogs;
#[path = "drawing_app.rs"]
pub mod drawing_app;
#[path = "drawing_store.rs"]
pub mod drawing_store;
#[path = "fake.rs"]
pub mod fake;
#[path = "i18n.rs"]
pub mod i18n;
#[path = "import_app.rs"]
pub mod import_app;
#[path = "old_data.rs"]
pub mod old_data;
#[path = "instance.rs"]
pub mod instance;
#[path = "backtest_app.rs"]
pub mod backtest_app;
#[path = "backtest_job.rs"]
pub mod backtest_job;
#[path = "backtest_settings.rs"]
pub mod backtest_settings;
#[path = "journal_app.rs"]
pub mod journal_app;
#[path = "platform_app.rs"]
pub mod platform_app;
#[path = "persist.rs"]
pub mod persist;
#[path = "colour_app.rs"]
pub mod colour_app;
#[path = "typing.rs"]
pub mod typing;
#[path = "prefs.rs"]
pub mod prefs;
#[path = "reference.rs"]
pub mod reference;
#[path = "replay_app.rs"]
pub mod replay_app;
#[path = "script_store.rs"]
pub mod script_store;
#[path = "strategy_app.rs"]
pub mod strategy_app;
#[path = "script_app.rs"]
pub mod script_app;
#[path = "script_editor.rs"]
pub mod script_editor;
#[path = "script_run.rs"]
mod script_run;
#[path = "script_panel.rs"]
pub mod script_panel;
pub use script_panel::ScriptMsg;
#[path = "sound.rs"]
pub mod sound;
#[path = "study_app.rs"]
pub mod study_app;
#[path = "trade_app.rs"]
pub mod trade_app;
#[path = "wheel_app.rs"]
pub mod wheel_app;
#[path = "window_frame.rs"]
pub mod window_frame;
#[path = "legend_app.rs"]
pub mod legend_app;

pub use cell::{Cell, ChartKey, DataSource};
use dialogs::{Dialog, DialogMsg};
use drawing_app::{DrawingMsg, DrawingUi};
use drawing_store::DrawingStore;
use i18n::msg;
/// The scrolled page of Settings, for the picture of its end.
pub const SETTINGS_PAGE: &str = "settings-page";
use persist::{LAYOUTS_KEY, TextFile, WORKSPACE_KEY};
use replay_app::ReplayMsg;
use wheel_app::WheelMsg;

/// Quick-select timeframe buttons shown in the top toolbar.
#[allow(dead_code)] // the intervals the tests walk
pub const TIMEFRAMES: &[(&str, &str)] = &[
    ("1", "1m"),
    ("5", "5m"),
    ("15", "15m"),
    ("30", "30m"),
    ("60", "1h"),
    ("240", "4h"),
    ("D", "1D"),
    ("W", "1W"),
];

/// Display wrapper for `ChartType` so it can be used directly in `iced::widget::pick_list`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChartTypeOption(pub ChartType);

impl ChartTypeOption {
    #[allow(dead_code)]
    pub const ALL: &'static [ChartTypeOption] = &[
        ChartTypeOption(ChartType::Candlestick),
        ChartTypeOption(ChartType::HollowCandle),
        ChartTypeOption(ChartType::Bar),
        ChartTypeOption(ChartType::Line),
        ChartTypeOption(ChartType::Area),
        ChartTypeOption(ChartType::Baseline),
        ChartTypeOption(ChartType::Columns),
        ChartTypeOption(ChartType::StepLine),
        ChartTypeOption(ChartType::HeikinAshi),
        ChartTypeOption(ChartType::Renko),
    ];
}

impl fmt::Display for ChartTypeOption {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(chart_type_label(self.0))
    }
}

pub fn chart_type_label(t: ChartType) -> &'static str {
    match t {
        ChartType::Candlestick => msg("chart.type.candlestick", "Candles"),
        ChartType::HollowCandle => msg("chart.type.hollow", "Hollow Candles"),
        ChartType::Bar => msg("chart.type.bar", "OHLC Bars"),
        ChartType::Line => msg("chart.type.line", "Line"),
        ChartType::Area => msg("chart.type.area", "Area"),
        ChartType::Baseline => msg("chart.type.baseline", "Baseline"),
        ChartType::Columns => msg("chart.type.columns", "Columns"),
        ChartType::StepLine => msg("chart.type.step", "Step Line"),
        ChartType::HeikinAshi => msg("chart.type.heikin", "Heikin-Ashi"),
        ChartType::Renko => msg("chart.type.renko", "Renko"),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RightPanel {
    #[default]
    None,
    Objects,
    DataWindow,
    Trade,
    Journal,
    Backtest,
    Script,
    Strategies,
    /// The replay's demo account.
    Account,
}

/// The one menu that is open, over the window that opened it.
#[derive(Debug, Clone, PartialEq)]
pub enum Menu {
    Tab(String),
    Goto,
    /// The right button on a chart, at this price where the pane has the market's prices.
    Price(Option<u64>),
    Account,
    More,
    Timeframe,
    /// The right button on a pane's price axis.
    Axis(String),
    /// The right button on the name of this indicator.
    Legend(String),
    /// The right button on the time axis.
    Time,
    /// The replay's update interval.
    Interval,
    /// Under the platform's name in the title bar.
    Platform,
}

/// A submenu of the More menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sub {
    Style,
    Layout,
    Presets,
    Alerts,
    Templates,
    Labels,
    Levels,
}

#[derive(Debug, Clone)]
pub enum Message {
    /// Input of the active chart.
    Chart(ChartInteraction),
    /// A button on this chart.
    OnChart(ChartKey, chart_acts::ChartAct),
    /// Input of one chart.
    Cell(ChartKey, ChartInteraction),
    /// A message from the widgets of one window, which then has the focus.
    In(window::Id, Box<Message>),
    #[allow(dead_code)]
    SelectSymbol(String),
    SymbolSearchChanged(String),
    SelectTimeframe(String),
    SelectChartType(ChartTypeOption),
    #[allow(dead_code)]
    CycleScaleMode,
    #[allow(dead_code)]
    SelectScaleMode(PriceScaleMode),
    ToggleTheme,
    FitView,
    ToggleRightPanel(RightPanel),
    IndicatorSearchChanged(String),
    AddIndicator(String),
    ToggleIndicatorVisible(String),
    RemoveIndicator(String),
    StartDemoMode,
    DismissError,
    FlushLiveFrame,
    Trade(trade_app::TradeMsg),
    Script(ScriptMsg),
    Strategy(strategy_app::StrategyMsg),
    StudyClock,
    /// A second passed: the countdown on the price axis.
    Clock,
    ToggleRail,
    ScreenshotCaptured(window::Screenshot),
    Feed(FeedEvent),
    Drawing(DrawingMsg),
    Journal(journal_app::JournalMsg),
    Agent(agent_app::AgentMsg),
    Backtest(backtest_app::BacktestMsg),
    WindowCloseRequested(window::Id),
    WindowResized(window::Id, Size),
    Frame(window::Id, FrameMsg),
    Pointer(window::Id, Point),
    PointerReleased,
    KeyPress { window: window::Id, chord: Option<String>, key: Option<zentra_drawings::Key> },
    AltPressed(window::Id),
    AltReleased(window::Id),

    SetLayout(LayoutId),
    ToggleSync(SyncLink),
    ToggleMaximize(ChartKey),
    /// The corner button of a single chart: the focused window fills the screen, or goes back.
    /// Trades this chart's place with the next one's.
    SwapCell(ChartKey),
    PopChart,
    SplitStart(Axis, usize, f32),
    /// A double click between two charts: equal sizes again.
    SplitReset(Axis),
    /// The side panel's edge is picked up, in this window.
    PanelGrab(window::Id),
    AddTab,
    SelectTab(String),
    /// The left button on a tab: brings it to front, and may start a drag.
    PressTab(String),
    /// The wheel over the tab strip, in pixels.
    WheelTabs(f32),
    TabsScrolled(f32),
    CloseTab(String),
    ReopenTab,
    MoveTab(String, isize),
    TabToWindow(String),
    TabToMain(String),
    StartRename(String),
    RenameInput(String),
    CommitRename,
    OpenMenu(Menu),
    CloseMenu,
    Dialog(DialogMsg),
    Replay(ReplayMsg),
    Wheel(WheelMsg),
    SaveWorkspace(u64),
    Submenu(Sub),
    DialogGrab,
    IndicatorTab(bool),
    SymbolTab(usize),
    /// A symbol of the search dialog, which then closes.
    PickSymbol(String),
    /// The symbol search, for this chart.
    SearchSymbol(ChartKey),
    Typing(typing::TypingMsg),
    FavoriteSymbol(String),
    /// Stars a timeframe for the chart bar, or takes the star away.
    FavoriteTimeframe(String),
    FavoriteIndicator(String),
    /// The pointer came over a row of the Indicators dialog, or left it.
    PickerHover(String, bool),
    Screenshot,
    Shoot(window::Id, PathBuf),
    Shot(PathBuf, window::Screenshot),
    NameTemplate,
    TemplateNameInput(String),
    SaveTemplate,
    CloseTemplate,
    ApplyTemplate(String),
    LoadPreset(String),
    RemoveIndicators,
    ToggleDrawingSync,
    Colour(colour_app::ColourMsg),
    ToggleAutoScale,
    ToggleInvertScale,
    /// Flips an on/off chart setting whose default is on.
    ToggleChartSetting(&'static str),
    /// The new tab page of the focused window.
    Home,
    HomeTool(RightPanel),
    Legend(ChartKey, legend_app::LegendMsg),
    ToggleVolume,
    /// One frame of the animations under way.
    Animate(std::time::Instant),
    Bench(Instant),
    /// The floating favourites bar is picked up.
    FavBarGrab,
    /// A tool on it goes down, and is clicked.
    FavToolGrab(&'static str),
    FavTool(&'static str),
    Swap(swap::SwapMsg),
    Import(import_app::ImportMsg),
    Platform(platform_app::PlatformMsg),
    /// For the page before there is an app; see `root`.
    Pick(platform_app::PickMsg),
    /// Saves everything and ends the app.
    Quit,
    /// The MetaTrader 5 ports were taken: look again.
    RetryPorts,
    /// A second Zentra was started.
    ShowWindow,
}

/// From one tool of the favourites bar to the next.
const FAV_STEP: f32 = 32.0;

/// A tool held on the favourites bar: where the pointer took it, and whether it moved since.
pub struct FavDrag {
    pub tool: &'static str,
    from: Option<f32>,
    pub moving: bool,
}

pub struct Split {
    pub window: window::Id,
    pub axis: Axis,
    pub index: usize,
    pub length: f32,
    /// The pointer and the sizes at the press.
    pub start: Option<(Point, zentra_workspace::grid::Tracks)>,
}

pub struct App {
    pub doc: Doc,
    pub cells: BTreeMap<ChartKey, Cell>,
    /// The chart the toolbar, panels and keys act on; always in `cells`.
    pub active: ChartKey,
    /// Workspace window that has the focus.
    pub focus: String,
    /// Open windows by workspace window id.
    pub windows: BTreeMap<String, window::Id>,
    pub minimized: BTreeSet<window::Id>,
    pub frames: BTreeMap<window::Id, window_frame::Frame>,
    pub sizes: BTreeMap<window::Id, Size>,
    pub is_dark: bool,
    /// Demo mode: every chart shows invented prices.
    pub demo: bool,
    pub right_panel: RightPanel,
    pub rail_hidden: bool,
    pub symbol_search: String,
    pub indicator_search: String,
    pub picker_hover: Option<String>,
    pub feed_tx: Option<mpsc::UnboundedSender<FeedCommand>>,
    pub feed_connected: bool,
    pub feed_symbols: Vec<FeedSymbol>,
    /// Whether the terminal has named its symbols; until then the list holds only the charts' own.
    pub symbols_listed: bool,
    pub last_error: Option<String>,
    subscribed: BTreeSet<(String, String)>,
    watched: BTreeSet<(String, String)>,
    pub flush_scheduled: bool,
    pub last_live_flush: Option<Instant>,
    pub live_redraw_count: u64,
    /// How long the last live flush worked.
    live_cost: Duration,
    /// When the user last moved the pointer, pressed a key or used a control.
    pub last_input: Instant,
    pub screenshot_path: Option<PathBuf>,
    pub drawing_store: DrawingStore,
    pub colours: colour_app::Colours,
    /// The copies of one drawing on several symbols.
    drawing_links: Vec<Vec<(drawing_store::Market, String)>>,
    pub drawing_ui: DrawingUi,
    /// Where the chart in use stands among the tab's charts, as last laid out.
    pub active_at: std::cell::Cell<(f32, f32)>,
    /// How wide the charts are together, as last laid out.
    pub grid_width: std::cell::Cell<f32>,
    draw_settings: Settings,
    draw_tool: Option<&'static str>,
    /// The chart whose tool and preferences the others last followed.
    synced: ChartKey,
    /// No relay and no terminal connection.
    offline: bool,
    /// A demo picture whose pointer is set.
    held: bool,
    pub workspace_file: TextFile,
    pub layouts_file: TextFile,
    layouts_memory: Option<String>,
    /// The document as last scheduled for saving.
    seen_doc: Doc,
    pub save_generation: u64,
    save_waiting: bool,
    close_warned: bool,
    pub menu: Option<Menu>,
    /// Where the pointer was when the menu opened.
    pub menu_at: Point,
    /// The starred timeframes when the menu opened: their list stays where it opened while starring
    /// moves its button.
    pub starred_at_open: Vec<String>,
    pub dialog: Option<Dialog>,
    pub renaming: Option<(String, String)>,
    pub split: Option<Split>,
    pub panel_grab: Option<window::Id>,
    /// The replay position under a held scrubber.
    pub scrub: Option<i64>,
    pub pointer: BTreeMap<window::Id, Point>,
    pub wheel: Wheel,
    pub wheel_window: Option<window::Id>,
    pub shortcuts: Shortcuts,
    pub trading: trade_app::Trading,
    pub submenu: Option<Sub>,
    /// How far the dialog in front was dragged, and where the drag last was.
    pub dialog_offset: iced::Vector,
    pub dialog_grab: Option<Option<Point>>,
    /// The floating favourites bar is being dragged, and where on it the pointer holds it.
    pub fav_grab: Option<Option<iced::Vector>>,
    pub fav_drag: Option<FavDrag>,
    pub swap_drag: Option<swap::SwapDrag>,
    /// The replay update interval last picked, for every later replay of this run.
    pub replay_pick: &'static str,
    /// The press on a chart while its start bar is picked: the time under it, and the scroll then.
    pub replay_press: Option<(ChartKey, i64, f64)>,
    /// The chart gliding to its start bar, and the moment the replay then starts at.
    pub replay_rewind: Option<(ChartKey, i64)>,
    /// A jump that waits for its stretch of history: the chart, the moment, a new demo account.
    pub replay_jump: Option<(ChartKey, i64, bool)>,
    /// Numbers the replay's fetches: only the answer to the last one asked is taken.
    pub replay_fetch: u64,
    /// A step was asked for before its bars had come.
    pub replay_owed: bool,
    /// The date typed under Go to, while its dialog is open.
    pub goto_input: Option<String>,
    pub indicator_builtin: bool,
    pub bench: Option<bench::Bench>,
    /// What the taskbar button shows of a sweep, in percent.
    taskbar: Option<u32>,
    /// Something happened that the reader waits for: the taskbar button lights up.
    attention: bool,
    /// When the frame before this one of an animation was drawn.
    last_frame: Option<std::time::Instant>,
    pub symbol_tab: usize,
    pub typing: typing::Typing,
    pub template_name: Option<String>,
    pub(crate) tool_front: Option<tabs_app::ToolFront>,
    pub tab_drag: Option<tabs_app::TabDrag>,
    /// How far each window's tab strip is scrolled.
    pub tab_scroll: f32,
    /// The indicator row under the pointer.
    pub legend_hover: Option<(ChartKey, String)>,
    /// The indicator row whose "Move to panel" menu is open.
    pub legend_move: Option<(ChartKey, String)>,
    pub notice: Option<String>,
    pub journal: journal_app::JournalUi,
    pub agent: agent_app::AgentUi,
    pub backtest: backtest_app::BacktestUi,
    pub scripts: script_store::ScriptStore,
    pub script_ui: script_panel::ScriptUi,
    script_runner: Option<script_run::Runner>,
    /// The script the Backtest panel is asked to select.
    pub backtest_request: Option<String>,
    /// Strategies asked onto the Strategies canvas.
    pub strategy_requests: Vec<String>,
    pub strategies: strategy_app::StrategyUi,
    /// A symbol and time range the Journal asked the chart to show.
    journal_range: Option<(String, i64, i64)>,
    pub(crate) started: Instant,
    /// The app's data folder; demo runs have none.
    /// Shared by every platform; Forex/CFD keeps its own files here too.
    pub data_dir: Option<PathBuf>,
    pub platform_dir: Option<PathBuf>,
    pub platform: Platform,
    /// The app is about to start again on another platform: nothing more is sent.
    pub switching: bool,
    /// The question before a switch: where to, and how many live strategies it stops.
    pub platform_ask: Option<(Platform, usize)>,
    /// Replaced in tests.
    pub relaunch: fn() -> Result<(), String>,
    /// The old Zentra's folder, which is only ever read.
    pub old_dir: Option<PathBuf>,
    /// Set while the MetaTrader 5 ports are taken.
    pub ports_retry: Option<mpsc::Sender<()>>,
}

impl Deref for App {
    type Target = Cell;
    fn deref(&self) -> &Cell {
        &self.cells[&self.active]
    }
}

impl DerefMut for App {
    fn deref_mut(&mut self) -> &mut Cell {
        self.cells.get_mut(&self.active).expect("the active chart always exists")
    }
}

const MIN_PANEL: f32 = 260.0;

fn panel_key(panel: RightPanel) -> &'static str {
    match panel {
        RightPanel::Account => "account",
        RightPanel::Backtest => "backtest",
        RightPanel::Script => "script",
        RightPanel::Strategies => "strategies",
        _ => "trade",
    }
}

fn to_bar(b: FeedBar) -> Ohlcv {
    Ohlcv { time_ms: b.time_ms, open: b.open, high: b.high, low: b.low, close: b.close, volume: b.volume }
}

impl App {
    #[allow(dead_code)]
    pub fn new() -> (Self, Task<Message>) {
        Self::new_with_options(LaunchOptions::default())
    }

    /// The user's data folder; demo and screenshot runs have none.
    pub(crate) fn data_dir(opts: &LaunchOptions) -> Option<PathBuf> {
        (!opts.demo && opts.screenshot_path.is_none())
            .then(|| zentra_backend::storage::default_app_data_dir().ok())
            .flatten()
    }

    /// Whether this run starts the relay and talks to a terminal.
    pub fn uses_mt5(&self) -> bool {
        !self.offline && self.platform == Platform::Forex
    }

    /// A run without the user's data.
    pub fn new_with_options(opts: LaunchOptions) -> (Self, Task<Message>) {
        let platform = opts.platform.unwrap_or(Platform::Forex);
        Self::open(opts, None, platform, None, None)
    }

    /// Opens `platform` with the files in `data_dir`. `imported` is what came over from the old
    /// Zentra, `unsaved` why the choice of the platform could not be saved.
    pub fn open(
        opts: LaunchOptions,
        data_dir: Option<PathBuf>,
        platform: Platform,
        imported: Option<import_app::ImportDialog>,
        unsaved: Option<String>,
    ) -> (Self, Task<Message>) {
        let old_dir = data_dir.as_ref().and_then(|_| zentra_backend::storage::legacy_app_data_dir());
        let crashed = data_dir.as_deref().and_then(crash::take_report);
        let demo_dir = opts.demo_old.as_deref().and_then(|old| {
            reference::use_file(&old.join("fixture.json"));
            let native = old.join("native");
            let _ = std::fs::remove_dir_all(&native);
            old_data::stage(old, &native).and_then(|_| old_data::apply_pending(&native, 0)).inspect_err(|e| eprintln!("{e}")).ok()?;
            Some(native)
        });
        let mut app = Self::build_initial(opts.demo, Dirs::new(data_dir.or(demo_dir), platform), platform);
        app.last_error = app.last_error.take().or(unsaved);
        app.old_dir = old_dir;
        app.dialog = imported.map(Dialog::Import);
        app.notice = crashed.map(|file| {
            format!("{} {file}", msg("crash.last", "Zentra closed unexpectedly last time. The report is in its data folder:"))
        });
        app.offline = opts.demo;
        if let Some(language) = &opts.language {
            app.doc.rest.insert("language".into(), json!(language));
        }
        let _ = app.after_update();
        if opts.demo {
            if opts.demo_trade {
                app.trading.use_fake(match opts.demo_fail.as_deref() {
                    Some("refuse") => Some(fake::FakeFail::Refuse),
                    Some("timeout") => Some(fake::FakeFail::Timeout),
                    _ => None,
                });
                app.right_panel = RightPanel::Trade;
            }
            app.setup_demo(&opts);
            let _ = app.after_update();
        }
        if let Some(ct) = opts.chart_type {
            let _ = app.update(Message::SelectChartType(ChartTypeOption(ct)));
        }
        if opts.demo || opts.chart_type.is_some() {
            app.last_plot_width = 1366.0;
            app.last_plot_height = 808.0;
            app.fit();
        }
        if opts.crosshair {
            app.demo_crosshair();
        }
        zentra_drawings::set_catalog(i18n::translated);
        if opts.demo_reference {
            app.setup_reference();
        }
        if let Some(tool) = opts.demo_tool.as_deref().filter(|_| opts.demo_reference) {
            app.view_state.last_plot_size = (app.last_plot_width, app.last_plot_height);
            app.demo_tool(tool);
            let _ = app.after_update();
        }
        if let Some(at) = opts.demo_at.as_deref().filter(|_| opts.demo_reference) {
            app.view_state.last_plot_size = (app.last_plot_width, app.last_plot_height);
            app.demo_at(at);
            let _ = app.after_update();
            // The computer's own pointer must not change the picture.
            app.held = true;
        }
        if opts.demo_drawings && opts.demo {
            app.view_state.last_plot_size = (app.last_plot_width, app.last_plot_height);
            app.add_demo_drawings();
            let _ = app.after_update();
        }
        if let Some(screen) = opts.open.as_deref().filter(|_| opts.demo_reference) {
            // Today's app has this switch off in its pictures.
            app.doc.rest.insert("syncDrawings".into(), json!(false));
            app.open_screen(screen);
            let _ = app.after_update();
        }
        app.bench = opts.demo_bench.then(bench::Bench::default);
        // Windows asked for while setting up were never run: ask again.
        app.windows.clear();
        let task = app.open_windows();
        // The Agents section ends the Advanced page, below the fold.
        let to_end = opts.open.as_deref() == Some("settings-agents");
        let agents = app.agent_start();
        let shot = if opts.screenshot_path.is_some() {
            app.screenshot_path = opts.screenshot_path;
            // No message between the last frame and the shot: a new layout without a frame loses
            // the text editor's text.
            let scroll = app.backtest.scroll;
            // The simulation's paths grow for a moment after its page is first drawn.
            let settle = if app.right_panel == RightPanel::Backtest && app.backtest.settings.tab == backtest_settings::Tab::Simulation { 3000 } else { 2500 };
            Task::future(tokio::time::sleep(Duration::from_millis(600)))
                .then(move |()| {
                    if to_end {
                        return iced::widget::operation::snap_to_end(SETTINGS_PAGE);
                    }
                    iced::widget::operation::scroll_to(backtest_app::PAGE, iced::widget::scrollable::AbsoluteOffset { x: None, y: (scroll > 0.0).then_some(scroll) })
                })
                // A message after the scroll, so a frame shows it.
                .chain(Task::done(Message::Backtest(backtest_app::BacktestMsg::Tick)))
                .chain(
                    Task::future(tokio::time::sleep(Duration::from_millis(settle - 600 + 300)))
                        .then(|()| window::oldest().and_then(|id| window::screenshot(id).map(Message::ScreenshotCaptured))),
                )
        } else {
            Task::none()
        };
        (app, Task::batch([task, shot, agents]))
    }

    /// An app whose files live in `dir`, without a relay.
    #[allow(dead_code)]
    pub fn new_in(dir: PathBuf) -> Self {
        Self::new_on(dir, Platform::Forex)
    }

    /// The same on any platform, with the shared files in `root`.
    #[allow(dead_code)]
    pub fn new_on(root: PathBuf, platform: Platform) -> Self {
        let mut app = Self::build_initial(false, Dirs::new(Some(root), platform), platform);
        app.offline = true;
        let _ = app.after_update();
        app
    }

    /// Never touches the disk.
    pub fn new_for_test() -> Self {
        let mut app = Self::build_initial(true, Dirs::default(), Platform::Forex);
        let _ = app.after_update();
        app
    }

    fn setup_demo(&mut self, opts: &LaunchOptions) {
        if opts.light {
            let _ = self.handle(Message::ToggleTheme);
        }
        if let Some(theme) = &opts.theme {
            self.apply_changes(None, std::collections::BTreeMap::from([("theme".to_string(), json!(theme))]));
        }
        if let Some(Value::Object(look)) = opts.demo_look.as_deref().and_then(|l| serde_json::from_str(l).ok()) {
            self.apply_changes(None, look.into_iter().collect());
        }
        if let Some(layout) = opts.demo_layout.as_deref().and_then(LayoutId::from_id) {
            let _ = self.handle(Message::SetLayout(layout));
            let tickers: Vec<&str> = DEMO_SYMBOLS.iter().map(|s| s.ticker).collect();
            if let Some(tab) = self.doc.tab_mut("main") {
                let ids: Vec<String> = tab.workspace.charts().iter().map(|c| c.id.clone()).collect();
                for (i, id) in ids.iter().enumerate().skip(1) {
                    tab.workspace.set_symbol(id, tickers[i % tickers.len()]);
                }
            }
        }
    }

    /// The reference pictures' charts, account and clock.
    pub(crate) fn setup_reference(&mut self) {
        let many = self.cells.len() > 1;
        for cell in self.cells.values_mut() {
            let mut bars = reference::bars(&cell.engine.symbol.ticker, &cell.engine.timeframe);
            bars.drain(..bars.len().saturating_sub(prefs::DEFAULT_BARS));
            if bars.is_empty() {
                continue;
            }
            let ids: Vec<String> = cell.engine.indicators.list().iter().map(|i| i.instance_id.clone()).collect();
            for id in ids.into_iter().filter(|_| !reference::is_custom()) {
                cell.remove_indicator(&id);
            }
            // What the studies fetched for the first, made-up bars does not fit these.
            cell.studies.iter_mut().for_each(|s| s.market = Default::default());
            // Shown as a connected terminal shows it; nothing is connected.
            cell.set_data_source(DataSource::Live);
            cell.last_plot_width = 1332.0;
            cell.last_plot_height = 809.0;
            cell.apply_bars_and_fit(bars);
            cell.fit();
            // Laid out once: a panel opening must not squeeze the bars. Of several charts each has its own width.
            cell.needs_fit = many;
            // The pictures' price range: 1.08000 at 719 px, 26990 px to the unit.
            // The pictures show EURUSD at this range; other markets fit their own bars.
            if cell.engine.symbol.ticker == "EURUSD" {
                let scale = cell.engine.price_scale_mut("main");
                (scale.auto_scale, scale.min, scale.max) = (false, 1.075_294, 1.105_269);
            }
            // The pictures were taken 5:14:30 before the last bar closed.
            cell.view_state.set_clock(if reference::is_custom() { reference::now() } else { reference::now() + 3_600_000 - 18_870_000 });
            cell.view_state.invalidate_base();
        }
        self.trading.use_reference();
        self.feed_symbols = reference::fixture()["symbols"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|s| {
                let text = |key: &str| s[key].as_str().map(str::to_string);
                serde_json::from_value(json!({ "name": text("ticker")?, "description": text("description"), "kind": text("type"), "digits": 5, "point": 0.00001 })).ok()
            })
            .collect();
        // The pictures' symbol list comes from a connected terminal.
        self.feed_connected = true;
        self.doc.rest.insert("syncDrawings".into(), json!(false));
        self.poll_trading();
        let _ = self.after_update();
    }

    /// What the broker says of a symbol.
    pub fn about(&self, ticker: &str) -> crate::icons::badges::About<'_> {
        let info = self.feed_symbols.iter().find(|s| s.name == ticker);
        crate::icons::badges::About {
            description: info.and_then(|i| i.description.as_deref()).unwrap_or(""),
            kind: info.and_then(|i| i.kind.as_deref()).unwrap_or(""),
        }
    }

    fn demo_crosshair(&mut self) {
        let cell: &mut Cell = self;
        let bars = cell.engine.display_bars_ref();
        if bars.is_empty() {
            return;
        }
        let idx = ((bars.len() * 3) / 4).min(bars.len() - 1);
        let bar = bars[idx];
        let geom = zentra_chart::layout::ChartGeometry::compute(
            Size::new(1440.0, 834.0),
            &cell.engine.panes,
            cell.engine.options.price_scale_position,
        );
        let x = geom.plot_x + cell.engine.time_scale.index_to_x(idx as f64, bars.len(), geom.plot_width);
        let y = geom
            .pane_by_id("main")
            .and_then(|p| cell.engine.price_scales.get("main").map(|s| s.price_to_y(bar.close, p.top, p.height)))
            .unwrap_or(260.0);
        cell.view_state.crosshair = CrosshairState {
            visible: true,
            x,
            y,
            pane_id: "main".to_string(),
            bar_index: Some(idx),
            time_ms: Some(bar.time_ms),
            price: Some(bar.close),
        };
        cell.view_state.invalidate_overlay();
    }

    fn build_initial(demo: bool, dirs: Dirs, platform: Platform) -> Self {
        let dir = dirs.platform.clone();
        let mut workspace_file = TextFile::new(dir.clone(), WORKSPACE_KEY);
        let mut error = None;
        let raw = workspace_file.read().unwrap_or_else(|e| {
            error = Some(e);
            None
        });
        let loaded = Doc::load_for(raw.as_deref(), &tabs_app::TOOLS.map(|t| t.0), platform.default_symbol());
        if loaded.damaged
            && let Some(raw) = &raw
        {
            let kept = workspace_file.keep_bad(raw);
            error = Some(match kept {
                Ok(()) => msg("error.workspace.damaged", "The saved workspace could not be read completely; a .bad copy was kept.").into(),
                Err(e) => e,
            });
        }
        let mut doc = loaded.app;
        if let Some(root) = dirs.root.as_deref().filter(|_| raw.is_none() || loaded.damaged) {
            platform_app::borrow_look(root, platform, &mut doc);
        }
        let (strategies, strategies_error) = strategy_app::StrategyUi::new(dir.clone());
        error = error.or(strategies_error);
        let mut app = App {
            focus: doc.windows[0].id.clone(),
            cells: BTreeMap::new(),
            active: Default::default(),
            windows: BTreeMap::new(),
            minimized: BTreeSet::new(),
            frames: BTreeMap::new(),
            sizes: BTreeMap::new(),
            is_dark: true,
            demo,
            right_panel: RightPanel::None,
            rail_hidden: false,
            symbol_search: String::new(),
            indicator_search: String::new(),
            picker_hover: None,
            feed_tx: None,
            feed_connected: false,
            feed_symbols: Vec::new(),
            symbols_listed: false,
            last_error: error,
            subscribed: BTreeSet::new(),
            watched: BTreeSet::new(),
            flush_scheduled: false,
            last_live_flush: None,
            live_redraw_count: 0,
            live_cost: Duration::ZERO,
            last_input: Instant::now(),
            screenshot_path: None,
            platform,
            switching: false,
            platform_ask: None,
            relaunch: platform_app::relaunch,
            data_dir: dirs.root.clone(),
            platform_dir: dir.clone(),
            old_dir: None,
            ports_retry: None,
            journal: journal_app::JournalUi::new(dir.clone(), platform.trades()),
            agent: Default::default(),
            backtest: backtest_app::BacktestUi::new(dir.clone()),
            scripts: script_store::ScriptStore::new(dirs.root.clone()),
            script_ui: Default::default(),
            script_runner: None,
            backtest_request: None,
            strategy_requests: Vec::new(),
            strategies,
            journal_range: None,
            drawing_store: DrawingStore::new(dir.clone()),
            colours: Default::default(),
            drawing_links: Vec::new(),
            trading: trade_app::Trading::new(&dirs),
            drawing_ui: DrawingUi::default(),
            active_at: Default::default(),
            grid_width: Default::default(),
            draw_settings: Settings::default(),
            draw_tool: None,
            synced: Default::default(),
            offline: false,
            held: false,
            workspace_file,
            layouts_file: TextFile::new(dir, LAYOUTS_KEY),
            layouts_memory: None,
            seen_doc: doc.clone(),
            save_generation: 0,
            save_waiting: false,
            close_warned: false,
            menu: None,
            menu_at: Point::ORIGIN,
            starred_at_open: Vec::new(),
            dialog: None,
            renaming: None,
            split: None,
            panel_grab: None,
            scrub: None,
            pointer: BTreeMap::new(),
            wheel: Wheel::default(),
            wheel_window: None,
            shortcuts: Shortcuts::from_json(doc.rest.get("shortcuts").map(Value::to_string).as_deref()),
            submenu: None,
            dialog_offset: iced::Vector::new(0.0, 0.0),
            dialog_grab: None,
            fav_grab: None,
            fav_drag: None,
            swap_drag: None,
            replay_pick: "1",
            replay_press: None,
            replay_rewind: None,
            replay_jump: None,
            replay_fetch: 0,
            replay_owed: false,
            goto_input: None,
            indicator_builtin: false,
            bench: None,
            last_frame: None,
            taskbar: None,
            attention: false,
            symbol_tab: 0,
            typing: Default::default(),
            template_name: None,
            tool_front: None,
            tab_drag: None,
            tab_scroll: 0.0,
            legend_hover: None,
            legend_move: None,
            notice: None,
            started: Instant::now(),
            doc,
        };
        let mut settings = zentra_drawings::Controller::default();
        if let Err(e) = app.drawing_store.load_settings(&mut settings) {
            app.last_error = Some(e);
        }
        app.draw_settings = settings.manager.settings;
        let first = app.doc.windows[0].active_tab().id.clone();
        app.doc.share_settings(&first);
        app
    }

    /// The dragged width of a side panel, else today's.
    pub fn panel_width(&self, panel: RightPanel) -> f32 {
        let saved = self.doc.rest.get("panelWidths").and_then(|w| w[panel_key(panel)].as_f64());
        let built_in = match panel {
            RightPanel::Account => 300.0,
            RightPanel::Strategies => 560.0,
            _ => 640.0,
        };
        let least = match panel {
            RightPanel::Script => 400.0,
            RightPanel::Strategies => 380.0,
            _ => MIN_PANEL,
        };
        saved.map_or(built_in, |w| (w as f32).max(least))
    }

    /// The saved theme of the tab in front.
    pub fn theme_id(&self) -> &str {
        self.workspace().rest.get("theme").and_then(Value::as_str).unwrap_or("quiet-dark")
    }

    pub fn now_ms(&self) -> i64 {
        self.started.elapsed().as_millis() as i64
    }

    /// The focused workspace window's tab in front.
    pub fn tab_id(&self) -> String {
        self.window_tab(&self.focus)
    }

    pub fn window_tab(&self, window: &str) -> String {
        let w = self.doc.windows.iter().find(|w| w.id == window).unwrap_or(&self.doc.windows[0]);
        w.active_tab().id.clone()
    }

    pub fn workspace(&self) -> &Workspace {
        &self.doc.tab(&self.active.0).expect("the active tab always exists").workspace
    }

    fn edit_workspace<R>(&mut self, f: impl FnOnce(&mut Workspace) -> R) -> Option<R> {
        let tab = self.active.0.clone();
        self.doc.tab_mut(&tab).map(|t| f(&mut t.workspace))
    }

    /// Changes the saved fields of the active chart.
    pub(crate) fn edit_chart(&mut self, f: impl FnOnce(&mut serde_json::Map<String, Value>)) {
        let id = self.active.1.clone();
        self.edit_workspace(|ws| {
            if let Some(c) = ws.chart_mut(&id) {
                f(&mut c.rest);
            }
        });
    }

    /// Sends the settings every chart shares to the other tabs.
    pub(crate) fn share(&mut self) {
        let tab = self.active.0.clone();
        // The shared set is taken from the tab's active chart, the one that changed.
        self.doc.share_settings(&tab);
    }

    fn store_indicators(&mut self) {
        let list = self.indicator_list();
        undo::record(self, &list);
        self.indicators = Some(list.clone());
        self.edit_chart(|rest| {
            rest.insert("indicators".into(), list);
        });
    }

    fn send(&self, command: FeedCommand) {
        if let Some(tx) = &self.feed_tx {
            let _ = tx.send(command);
        }
    }

    pub fn title(&self, window: window::Id) -> String {
        let tab = self.window_tab(&self.doc_window(window));
        let Some(tab) = self.doc.tab(&tab) else { return "Zentra".into() };
        let chart = tab.workspace.active();
        format!("Zentra — {} ({})", chart.symbol, zentra_core::format_timeframe_label(&chart.timeframe))
    }

    pub fn theme(&self, _window: window::Id) -> Theme {
        zentra_theme(ChartPalette::of(self.theme_id()), self.is_dark)
    }

    /// The workspace window shown in an OS window.
    pub fn doc_window(&self, id: window::Id) -> String {
        self.windows.iter().find(|w| *w.1 == id).map_or_else(|| self.doc.windows[0].id.clone(), |w| w.0.clone())
    }

    /// Opens OS windows for new workspace windows and closes those that are gone.
    fn open_windows(&mut self) -> Task<Message> {
        let mut tasks = Vec::new();
        let gone: Vec<String> = self.windows.keys().filter(|k| !self.doc.windows.iter().any(|w| &w.id == *k)).cloned().collect();
        for key in gone {
            if let Some(id) = self.windows.remove(&key) {
                self.minimized.remove(&id);
                self.pointer.remove(&id);
                self.frames.remove(&id);
                tasks.push(window::close(id));
            }
        }
        for (i, w) in self.doc.windows.iter().enumerate() {
            if !self.windows.contains_key(&w.id) {
                // Demo windows keep their size: screenshots of them are compared.
                let (id, open) = window_frame::open(window_frame::settings(i == 0, i == 0 && !self.demo));
                self.windows.insert(w.id.clone(), id);
                self.frames.insert(id, window_frame::Frame::default());
                tasks.push(open);
            }
        }
        Task::batch(tasks)
    }

    pub fn subscription(&self) -> Subscription<Message> {
        let mut all = vec![
            iced::event::listen_with(drawing_app::key_event),
            iced::event::listen_with(wheel_app::pointer_event),
        ];
        all.extend(window_frame::events());
        if let Some(shown) = instance::subscription() {
            all.push(shown.map(|()| Message::ShowWindow));
        }
        if self.backtest.ticking.is_some() && self.right_panel == RightPanel::Backtest {
            all.push(iced::time::every(Duration::from_millis(zentra_chart::FRAME_MS)).map(|_| Message::Backtest(backtest_app::BacktestMsg::Tick)));
        }
        if let Some(every) = self.replay_interval() {
            all.push(iced::time::every(every).map(|_| Message::Replay(ReplayMsg::Tick)));
        }
        if self.trade_connected() {
            let every = Duration::from_millis(zentra_trading::feed::POLL_MS as u64);
            all.push(iced::time::every(every).map(|_| Message::Trade(trade_app::TradeMsg::Poll)));
        }
        // Only while a confirmation or a result is on screen.
        if self.trading.ticking() {
            all.push(iced::time::every(Duration::from_millis(100)).map(|_| Message::Trade(trade_app::TradeMsg::Tick)));
        }
        if self.agent_ticking() {
            all.push(iced::time::every(Duration::from_millis(40)).map(|_| Message::Agent(agent_app::AgentMsg::Poll)));
        }
        if self.studies_need_clock() {
            all.push(iced::time::every(Duration::from_secs(1)).map(|_| Message::StudyClock));
        }
        if self.scripts_running() {
            all.push(iced::time::every(Duration::from_millis(40)).map(|_| Message::Script(ScriptMsg::Ready)));
        }
        if self.strategies.busy() {
            all.push(iced::time::every(Duration::from_millis(40)).map(|_| Message::Strategy(strategy_app::StrategyMsg::Ready)));
        }
        // The canvas charts read their market again only while they are on screen.
        // Only while some chart counts down to the close of its bar.
        if self.cells.values().any(|c| c.data_source == DataSource::Live) && !self.offline && !self.journal_covers() {
            all.push(iced::time::every(Duration::from_secs(1)).map(|_| Message::Clock));
        }
        if self.bench.is_some() {
            all.push(window::frames().map(Message::Bench));
        }
        // Only while something moves.
        if self.right_panel == RightPanel::Journal {
            all.push(iced::event::listen_with(journal_app::window_event));
        }
        if self.cells.values().any(|c| c.view_state.animating()) && !self.journal_covers() {
            all.push(window::frames().map(Message::Animate));
        }
        if self.uses_mt5() {
            all.push(mt5_subscription().map(Message::Feed));
        }
        Subscription::batch(all)
    }

    pub fn update(&mut self, message: Message) -> Task<Message> {
        if matches!(message, Message::Pointer(..) | Message::KeyPress { .. } | Message::In(..)) {
            self.last_input = Instant::now();
        }
        // Pointer moves only matter while something follows them.
        if let Message::Pointer(window, at) = message {
            self.pointer.insert(window, at);
            let dragging = self.swap_drag.is_some() || self.drawing_ui.grab.is_some() || self.dialog_grab.is_some() || self.fav_grab.is_some() || self.fav_drag.is_some() || self.tab_drag.is_some() || self.journal.grab.is_some();
            if self.split.is_none() && self.panel_grab.is_none() && self.wheel.open.is_none() && !dragging {
                return Task::none();
            }
        }
        let task = self.handle(message);
        Task::batch([task, self.after_update()])
    }

    fn handle(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::In(window, message) => {
                self.focus = self.doc_window(window);
                self.refresh_active();
                return self.handle(*message);
            }
            Message::Drawing(m) => {
                self.update_drawing(m);
                // Escape may have dropped the drawing being placed.
                self.show_draft(&self.active.clone());
            }
            Message::Colour(m) => {
                if let Some(paint) = self.update_colours(m) {
                    return self.handle(paint);
                }
            }
            Message::Journal(m) => return self.update_journal(m),
            Message::Agent(m) => return self.update_agent(m),
            Message::Backtest(m) => return self.update_backtest(m),
            Message::Trade(m) => {
                let closed = self.trading.size_edit.is_none();
                self.update_trade(m);
                if closed && self.trading.size_edit.is_some() {
                    return iced::widget::operation::focus(trade_app::SIZE_FIELD);
                }
            }
            Message::Script(m) => return self.update_script(m),
            Message::Strategy(m) => {
                let search = matches!(&m, strategy_app::StrategyMsg::Open(o) if matches!(**o, strategy_app::Overlay::Symbols { .. }));
                self.update_strategy(m);
                if search {
                    return iced::widget::operation::focus("strategy-search");
                }
            }
            Message::StudyClock => self.run_studies(true),
            Message::Clock => {
                let now = self.trading.now();
                for cell in self.cells.values_mut().filter(|c| c.data_source == DataSource::Live) {
                    cell.view_state.set_clock(now);
                }
            }
            Message::Bench(at) => return self.bench_frame(at),
            Message::Animate(at) => {
                let ms = self.last_frame.map_or(8.0, |last| (at - last).as_secs_f32() * 1000.0);
                let mut moved = Vec::new();
                for (key, cell) in self.cells.iter_mut().filter(|c| c.1.view_state.animating()) {
                    let before = cell.engine.time_scale.right_offset;
                    cell.view_state.tick(&mut cell.engine, ms);
                    if cell.engine.time_scale.right_offset != before {
                        moved.push((key.clone(), cell.last_plot_width));
                    }
                }
                // A thrown chart can run into the start of its history.
                for (key, width) in moved {
                    self.load_older(&key, width);
                }
                self.follow_rewind();
                self.last_frame = self.cells.values().any(|c| c.view_state.animating()).then_some(at);
            }
            Message::FavBarGrab => self.fav_grab = Some(None),
            Message::FavToolGrab(tool) => self.fav_drag = Some(FavDrag { tool, from: None, moving: false }),
            // The release that ends a drag is not a click.
            Message::FavTool(tool) if !self.fav_drag.as_ref().is_some_and(|d| d.moving) => {
                return self.handle(Message::Drawing(drawing_app::DrawingMsg::Tool(tool)));
            }
            Message::FavTool(_) => {}
            Message::Swap(m) => self.update_swap(m),
            Message::ToggleRail => self.rail_hidden = !self.rail_hidden,
            Message::Dialog(m) => self.update_dialog(m),
            Message::Replay(m) => {
                let asks = matches!(m, replay_app::ReplayMsg::GoToAsk);
                self.update_replay(m);
                if asks {
                    return iced::widget::operation::focus("dialog-field");
                }
            }
            Message::Wheel(m) => return self.update_wheel(m),
            Message::Frame(id, m) => return self.update_frame(id, m),
            Message::WindowCloseRequested(id) => {
                let window = self.doc_window(id);
                if window == self.doc.windows[0].id {
                    return self.close();
                }
                self.commit_drawings();
                self.doc.close_window(&window);
                self.focus = self.doc.windows[0].id.clone();
                self.fit_latest_again();
            }
            Message::WindowResized(id, size) => {
                if size.width < 1.0 || size.height < 1.0 {
                    self.minimized.insert(id);
                } else {
                    self.minimized.remove(&id);
                    self.sizes.insert(id, size);
                }
                return window::is_maximized(id).map(move |on| Message::Frame(id, FrameMsg::Maximized(on)));
            }
            Message::Chart(ref i) | Message::Cell(_, ref i) if self.held && !matches!(i, ChartInteraction::Resized { .. }) => {}
            Message::Chart(interaction) => {
                let key = self.active.clone();
                return self.chart_input(key, interaction);
            }
            Message::Cell(key, interaction) => return self.chart_input(key, interaction),
            Message::SelectSymbol(ticker) => self.select_symbol(ticker.trim()),
            Message::SymbolSearchChanged(query) => {
                self.symbol_search = query.to_uppercase();
                return self.restart_symbols();
            }
            Message::SearchSymbol(key) => {
                self.activate(key);
                return self.update_typing(typing::TypingMsg::Toggle(typing::Picker::Symbols));
            }
            Message::Typing(m) => return self.update_typing(m),
            Message::SelectTimeframe(tf) => {
                self.menu = None;
                let tf = normalize_timeframe(&tf);
                self.last_error = None;
                let id = self.active.1.clone();
                self.edit_workspace(|ws| ws.set_timeframe(&id, &tf));
                self.link_popped(SyncLink::Timeframe);
            }
            Message::SelectChartType(option) => {
                self.menu = None;
                self.edit_chart(|rest| {
                    rest.insert("priceStyle".into(), json!(option.0.id()));
                });
                self.share();
            }
            Message::CycleScaleMode => {
                let next = match self.engine.options.price_scale_mode {
                    PriceScaleMode::Linear => "logarithmic",
                    PriceScaleMode::Logarithmic => "percentage",
                    PriceScaleMode::Percentage => "indexed",
                    PriceScaleMode::Indexed => "linear",
                };
                self.set_config("priceScale", json!(next));
                self.share();
            }
            Message::SelectScaleMode(mode) => {
                self.menu = None;
                let id = match mode {
                    PriceScaleMode::Linear => "linear",
                    PriceScaleMode::Logarithmic => "logarithmic",
                    PriceScaleMode::Percentage => "percentage",
                    PriceScaleMode::Indexed => "indexed",
                };
                self.set_config("priceScale", json!(id));
                self.share();
            }
            Message::ToggleTheme => {
                let (style, light) = zentra_chart::split(self.theme_id());
                let next = zentra_chart::id_of(style, !light);
                self.edit_workspace(|ws| ws.rest.insert("theme".into(), json!(next)));
                self.share();
            }
            Message::StartDemoMode => {
                self.last_error = None;
                self.demo = true;
                for cell in self.cells.values_mut() {
                    // Loaded again, as demo data.
                    cell.want = Default::default();
                    cell.pending_load = None;
                    cell.set_data_source(DataSource::Demo);
                }
                if find_demo_spec(&self.engine.symbol.ticker).is_none() {
                    let was: Vec<String> = self.all_charts_mut().map(|c| c.symbol.clone()).collect();
                    self.select_symbol("EURUSD");
                    // Linked charts changed with it. Saved with the chart: the app may close first.
                    for (chart, was) in self.all_charts_mut().zip(was) {
                        if chart.symbol != was {
                            chart.rest.insert(BEFORE_DEMO.into(), json!(was));
                        }
                    }
                }
            }
            Message::DismissError => {
                self.last_error = None;
                self.notice = None;
            }
            Message::FitView => {
                self.menu = None;
                let from = zentra_chart::view_of(&self.engine);
                self.price_scale_mut_main();
                self.reset_view(from);
            }
            Message::ToggleRightPanel(RightPanel::Trade) if !self.platform.trades() => {}
            Message::ToggleRightPanel(panel) => {
                self.menu = None;
                let was = self.right_panel;
                self.right_panel = if was == panel { RightPanel::None } else { panel };
                self.trade_panel_changed(was);
            }
            Message::IndicatorSearchChanged(q) => self.indicator_search = q,
            Message::AddIndicator(id) => {
                if self.add_study(&id) || self.add_indicator(&id, None).is_some() {
                    self.refit();
                    self.store_indicators();
                }
            }
            Message::ToggleIndicatorVisible(instance) => {
                self.toggle_indicator(&instance);
                self.refit();
                self.store_indicators();
            }
            Message::RemoveIndicator(instance) => {
                self.remove_indicator(&instance);
                self.refit();
                self.store_indicators();
            }
            Message::Import(m) => self.update_import(m),
            Message::Quit => return self.close(),
            Message::Platform(m) => return self.update_platform(m),
            // The second press of a double click on a card.
            Message::Pick(_) => {}
            Message::RetryPorts => {
                if let Some(retry) = self.ports_retry.take() {
                    self.last_error = None;
                    let _ = retry.try_send(());
                }
            }
            Message::ShowWindow => {
                let main = self.windows.get(&self.doc.windows[0].id).copied();
                return main.map_or_else(Task::none, window_frame::show);
            }
            Message::FlushLiveFrame => {
                self.flush_scheduled = false;
                self.flush_live();
            }
            Message::ScreenshotCaptured(shot) => {
                if let Some(path) = self.screenshot_path.take() {
                    save_screenshot(&path, &shot);
                }
                return iced::exit();
            }
            Message::Feed(ev) => return self.agent_mt5(ev).map_or_else(Task::none, |ev| self.handle_feed_event(ev)),
            Message::Pointer(window, at) => self.pointer_moved(window, at),
            Message::PointerReleased => {
                self.split = None;
                self.panel_grab = None;
                self.dialog_grab = None;
                self.drawing_ui.grab = None;
                self.fav_grab = None;
                self.fav_drag = None;
                self.journal.grab = None;
                if self.drop_tab() {
                    return self.handle(Message::Typing(typing::TypingMsg::Toggle(typing::Picker::Symbols)));
                }
                if let Some(click) = self.drop_swap() {
                    return self.handle(click);
                }
            }
            Message::Submenu(sub) => self.open_submenu(sub),
            Message::DialogGrab => self.dialog_grab = Some(None),
            Message::IndicatorTab(builtin) => self.indicator_builtin = builtin,
            Message::SymbolTab(at) => {
                self.symbol_tab = at;
                return self.restart_symbols();
            }
            Message::PickSymbol(ticker) => {
                self.select_symbol(ticker.trim());
                self.typing.picker = None;
            }
            Message::FavoriteSymbol(ticker) => self.favorite(app_menus::FAVORITES, ticker),
            Message::FavoriteIndicator(id) => self.favorite(app_menus::INDICATORS, id),
            Message::PickerHover(row, true) => self.picker_hover = Some(row),
            Message::PickerHover(row, false) => {
                if self.picker_hover.as_ref() == Some(&row) {
                    self.picker_hover = None;
                }
            }
            Message::FavoriteTimeframe(tf) => self.favorite(app_menus::TIMEFRAMES, tf),
            Message::Screenshot => return self.download_screenshot(),
            Message::Shoot(id, path) => return Self::shoot(id, path),
            Message::Shot(path, shot) => {
                save_screenshot(&path, &shot);
                self.notice = Some(format!("{} {}", msg("toast.saved", "Saved"), path.display()));
            }
            Message::NameTemplate => {
                self.menu = None;
                self.template_name = Some(String::new());
                return iced::widget::operation::focus("dialog-field");
            }
            Message::TemplateNameInput(name) => self.template_name = Some(name),
            Message::SaveTemplate => self.save_template(),
            Message::CloseTemplate => self.template_name = None,
            Message::ApplyTemplate(name) => self.apply_template(&name),
            Message::LoadPreset(name) => self.load_preset(name),
            Message::RemoveIndicators => {
                self.menu = None;
                self.remove_indicators();
            }
            Message::ToggleVolume => {
                let hide = self.view_state.volume;
                self.view_state.volume = !hide;
                // Added again it goes behind the rest, like any indicator.
                if !hide {
                    self.view_state.z.remove(zentra_chart::VOLUME);
                    self.stack(zentra_chart::VOLUME, false);
                }
                let z = self.view_state.z_of(zentra_chart::VOLUME);
                self.view_state.invalidate_base();
                self.edit_chart(|rest| {
                    rest.insert("volumeOff".into(), json!(hide));
                    rest.insert("volumeZ".into(), json!(z));
                });
            }
            Message::ToggleDrawingSync => self.toggle_drawing_sync(),
            Message::ToggleAutoScale => {
                self.menu = None;
                let scale = self.engine.price_scale_mut("main");
                scale.auto_scale = !scale.auto_scale;
                self.view_state.invalidate_base();
            }
            Message::ToggleChartSetting(key) => {
                self.menu = None;
                let config = self.chart_config();
                let saved = if key.starts_with("indicator") { self.workspace().active().rest.get(key).cloned() } else { config.get(key).cloned() };
                let now = saved.and_then(|v| v.as_bool()).unwrap_or(match key {
                    "includeOverlaysInAutoScale" => zentra_core::ChartOptions::default().include_overlays_in_autoscale,
                    "bidAskLines" => false,
                    _ => true,
                });
                self.apply_changes(None, BTreeMap::from([(key.to_string(), json!(!now))]));
            }
            Message::ToggleInvertScale => {
                self.menu = None;
                let next = !self.engine.options.price_scale_inverted;
                self.apply_changes(None, BTreeMap::from([("invertScale".to_string(), json!(next))]));
            }
            Message::Home => {
                self.menu = None;
                self.renaming = None;
                self.commit_drawings();
                let window = self.focus.clone();
                self.doc.add_home(&window);
                self.read_library();
                return iced::widget::operation::snap_to_end(tabs_app::STRIP);
            }
            Message::HomeTool(panel) => self.pick_tool(panel),
            Message::Legend(key, m) => self.update_legend(key, m),
            Message::KeyPress { window, chord, key } => return self.key_press(window, chord, key),
            Message::AltPressed(window) => return self.alt_pressed(window),
            Message::AltReleased(window) => return self.alt_released(window),
            Message::SetLayout(layout) => {
                self.commit_drawings();
                self.edit_workspace(|ws| ws.set_layout(layout));
                let tab = self.active.0.clone();
                self.doc.apply_shared(&tab);
            }
            Message::ToggleSync(link) => {
                self.commit_drawings();
                self.edit_workspace(|ws| {
                    let on = !ws.sync.get(link);
                    ws.set_sync(link, on)
                });
                // Charts without the crosshair link drop what they were shown.
                for cell in self.cells.values_mut() {
                    cell.view_state.ghost = None;
                    cell.view_state.invalidate_overlay();
                }
            }
            Message::OnChart(key, act) => return self.chart_act(key, act),
            Message::ToggleMaximize(key) => {
                self.activate(key.clone());
                self.edit_workspace(|ws| ws.toggle_maximize(&key.1));
            }
            Message::SwapCell(key) => {
                self.activate(key.clone());
                self.edit_workspace(|ws| {
                    let ids: Vec<String> = ws.charts().iter().map(|c| c.id.clone()).collect();
                    let at = ids.iter().position(|id| *id == key.1)?;
                    Some(ws.swap(&key.1, &ids[(at + 1) % ids.len()]))
                });
            }
            Message::PopChart => {
                self.menu = None;
                self.commit_drawings();
                let tab = self.active.0.clone();
                if let Some(window) = self.doc.pop_chart(&tab) {
                    self.focus = window;
                }
                self.fit_latest_again();
            }
            Message::PanelGrab(window) => self.panel_grab = Some(window),
            Message::SplitStart(axis, index, length) => {
                let window = self.windows.get(&self.focus).copied().unwrap_or_else(window::Id::unique);
                let at = self.pointer.get(&window).copied();
                let start = at.zip(self.edit_workspace(|ws| ws.tracks.clone()));
                self.split = Some(Split { window, axis, index, length, start });
            }
            Message::SplitReset(axis) => {
                self.split = None;
                self.edit_workspace(|ws| ws.tracks.reset(axis));
            }
            Message::AddTab => {
                self.menu = None;
                let tab = self.tab_id();
                if !self.doc.fill(&tab, None) {
                    let window = self.focus.clone();
                    self.doc.add_tab(&window);
                }
            }
            Message::PressTab(id) => self.press_tab(id),
            Message::WheelTabs(by) => {
                return iced::widget::operation::scroll_by(tabs_app::STRIP, iced::widget::scrollable::AbsoluteOffset { x: by, y: 0.0 });
            }
            Message::TabsScrolled(x) => self.tab_scroll = x,
            Message::SelectTab(id) => {
                self.renaming = None;
                self.doc.select(&id);
            }
            Message::CloseTab(id) => {
                self.menu = None;
                self.commit_drawings();
                self.doc.close_tab(&id);
            }
            Message::ReopenTab => {
                let window = self.focus.clone();
                self.doc.reopen(&window);
            }
            Message::MoveTab(id, step) => {
                self.menu = None;
                if let Some(w) = self.doc.windows.iter().find(|w| w.id == self.focus)
                    && let Some(at) = w.tabs.iter().position(|t| t.id == id)
                {
                    self.doc.reorder(&id, at.saturating_add_signed(step));
                }
            }
            Message::TabToWindow(id) => {
                self.menu = None;
                if let Some(window) = self.doc.move_to_window(&id) {
                    self.focus = window;
                }
            }
            Message::TabToMain(id) => {
                self.menu = None;
                self.commit_drawings();
                if self.doc.move_to_main(&id) {
                    self.focus = self.doc.windows[0].id.clone();
                }
                self.fit_latest_again();
            }
            Message::StartRename(id) => {
                self.menu = None;
                let name = self.doc.tab(&id).map(|t| self.tab_label(t)).unwrap_or_default();
                self.renaming = Some((id, name));
                return iced::widget::operation::focus("tab-name");
            }
            Message::RenameInput(name) => {
                if let Some(r) = &mut self.renaming {
                    r.1 = name;
                }
            }
            Message::CommitRename => {
                if let Some((id, name)) = self.renaming.take() {
                    // Leaving the symbol as it was does not pin it.
                    let shown = self.doc.tab(&id).map(|t| (t.name.is_none(), self.tab_label(t)));
                    if shown != Some((true, name.clone())) {
                        self.doc.rename(&id, &name);
                    }
                }
            }
            Message::OpenMenu(menu) => {
                let window = self.windows.get(&self.focus);
                self.menu_at = window.and_then(|w| self.pointer.get(w)).copied().unwrap_or(Point::new(200.0, 60.0));
                self.starred_at_open = self.favorite_timeframes();
                self.submenu = None;
                self.menu = (self.menu.as_ref() != Some(&menu)).then_some(menu);
            }
            Message::CloseMenu => {
                self.menu = None;
                self.submenu = None;
            }
            Message::SaveWorkspace(generation) => {
                if generation == self.save_generation {
                    self.save_waiting = false;
                    return self.save_workspace();
                }
            }
        }
        Task::none()
    }

    /// Charts showing their newest bars fit again once their new size is known.
    fn fit_latest_again(&mut self) {
        for cell in self.cells.values_mut() {
            cell.needs_fit |= cell.engine.time_scale.right_offset >= -0.5;
        }
    }

    pub fn tab_label(&self, tab: &zentra_workspace::app::Tab) -> String {
        tab.name.clone().unwrap_or_else(|| tab.workspace.active().symbol.clone())
    }

    fn price_scale_mut_main(&mut self) {
        self.engine.price_scale_mut("main").auto_scale = true;
    }

    pub(crate) fn set_config(&mut self, key: &str, value: Value) {
        self.edit_chart(|rest| {
            let config = rest.entry("rendererConfig").or_insert_with(|| json!({}));
            if !config.is_object() {
                *config = json!({});
            }
            config[key] = value;
        });
    }

    /// The charts of every tab, also those a smaller grid keeps aside.
    fn all_charts_mut(&mut self) -> impl Iterator<Item = &mut zentra_workspace::workspace::Chart> {
        self.doc.windows.iter_mut().flat_map(|w| w.tabs.iter_mut()).flat_map(|t| t.workspace.all_charts_mut())
    }

    fn select_symbol(&mut self, ticker: &str) {
        if ticker.is_empty() {
            return;
        }
        self.last_error = None;
        if !self.feed_connected {
            if !self.demo {
                self.last_error = Some(msg("error.offline", "MT5 is offline — switch to Demo Mode to view synthetic bars").into());
                return;
            }
            if find_demo_spec(ticker).is_none() {
                self.last_error = Some(format!("{}: {ticker}", msg("error.demo_symbol", "Unknown demo symbol")));
                return;
            }
        }
        self.commit_drawings();
        let id = self.active.1.clone();
        self.edit_workspace(|ws| ws.set_symbol(&id, ticker));
        self.link_popped(SyncLink::Symbol);
    }

    /// A popped-out chart and the grid it came from follow the grid's links.
    fn link_popped(&mut self, link: SyncLink) {
        let source = self.active.0.clone();
        let chart = self.workspace().active().clone();
        let tabs: Vec<String> = self.doc.windows.iter().flat_map(|w| w.tabs.iter()).filter_map(|t| {
            let (from, _) = t.popped.as_ref()?;
            if t.id == source { Some(from.clone()) } else { (*from == source).then(|| t.id.clone()) }
        }).collect();
        for tab in tabs {
            // The grid's switches decide.
            let grid = if self.doc.tab(&source).is_some_and(|t| t.popped.is_some()) { &tab } else { &source };
            if !self.doc.tab(grid).is_some_and(|t| t.workspace.sync.get(link)) {
                continue;
            }
            if let Some(t) = self.doc.tab_mut(&tab) {
                let id = t.workspace.active().id.clone();
                if link == SyncLink::Symbol {
                    t.workspace.set_symbol(&id, &chart.symbol);
                } else {
                    t.workspace.set_timeframe(&id, &chart.timeframe);
                }
            }
        }
    }

    /// The top left chart of the tab in front, which the bar lies on.
    pub fn bar_cell(&self) -> &Cell {
        let tab = &self.active.0;
        let first = self.doc.tab(tab).and_then(|t| self.cells.get(&(tab.clone(), t.workspace.corner().to_string())));
        first.unwrap_or(self)
    }

    pub fn activate(&mut self, key: ChartKey) {
        if let Some(window) = self.doc.windows.iter().find(|w| w.tabs.iter().any(|t| t.id == key.0)) {
            self.focus = window.id.clone();
        }
        if let Some(tab) = self.doc.tab_mut(&key.0) {
            tab.workspace.set_active(&key.1);
        }
        if self.cells.contains_key(&key) && key != self.active {
            self.drawing_ui.editor_closed(&mut self.cells, &self.active);
            self.active = key;
        }
    }

    fn chart_input(&mut self, key: ChartKey, interaction: ChartInteraction) -> Task<Message> {
        use ChartInteraction as I;
        if !self.cells.contains_key(&key) {
            return Task::none();
        }
        match interaction {
            I::Mark(input) => {
                self.mark_input(key, input);
                return Task::none();
            }
            I::AxisMenu { pane_id } => {
                self.activate(key);
                self.menu_at = self.pointer_at();
                self.menu = Some(Menu::Axis(pane_id));
                return Task::none();
            }
            I::TimeMenu => {
                self.activate(key);
                self.menu_at = self.pointer_at();
                self.menu = Some(Menu::Time);
                return Task::none();
            }
            I::Menu { price, at } => {
                self.activate(key);
                self.select_under(at);
                self.menu_at = self.windows.get(&self.focus).and_then(|w| self.pointer.get(w)).copied().unwrap_or(Point::new(200.0, 200.0));
                self.menu = Some(Menu::Price(price.map(f64::to_bits)));
                return Task::none();
            }
            _ => {}
        }
        let press = matches!(
            interaction,
            I::Pressed { .. } | I::Drawing { input: Input::Down { .. }, .. } | I::PanPlot { .. } | I::ZoomTime { .. }
        );
        if press {
            self.activate(key.clone());
            if matches!(interaction, I::Pressed { .. } | I::Drawing { .. }) {
                self.drawing_ui.open_group = None;
                self.drawing_ui.open_magnet = false;
                self.drawing_ui.popover = None;
                self.close_editor(true);
                self.close_settings(true);
                self.menu = None;
                self.press_replay_bar(&key);
            }
        }
        // Where this chart's pointer is, for its linked charts.
        let pointer = match &interaction {
            I::CrosshairMoved(state) => Some(Some(state.clone())),
            I::Drawing { crosshair: Some(state), .. } => Some(Some(state.clone())),
            I::CrosshairLeft => Some(None),
            _ => None,
        };
        let drawn = matches!(interaction, I::Drawing { .. });
        let Some(cell) = self.cells.get_mut(&key) else { return Task::none() };
        match &interaction {
            I::FitContent { plot_width } | I::ZoomTime { plot_width, .. } => cell.last_plot_width = *plot_width,
            I::PanPlot { plot_width, plot_height, .. }
            | I::PanPane { plot_width, plot_height, .. }
            | I::Resized { plot_width, plot_height } => {
                cell.last_plot_width = *plot_width;
                cell.last_plot_height = *plot_height;
            }
            _ => {}
        }
        let reset = matches!(interaction, I::DefaultView);
        let released = matches!(interaction, I::Released | I::Drawing { input: Input::Up { .. }, .. });
        let fit = matches!(interaction, I::Resized { .. }) && std::mem::take(&mut cell.needs_fit);
        // What can bring the oldest bars on screen.
        let pan_width = match &interaction {
            I::PanPlot { plot_width, .. } | I::PanPane { plot_width, .. } | I::ZoomTime { plot_width, .. } => Some(*plot_width),
            _ => None,
        };
        // A chart the reader moved is theirs: no later change of size fits it.
        cell.needs_fit &= pan_width.is_none();
        apply_interaction(&mut cell.engine, &mut cell.view_state, interaction);
        if reset {
            let from = zentra_chart::view_of(&cell.engine);
            cell.reset_view(from);
        } else if fit {
            cell.fit();
        }
        if let Some(width) = pan_width {
            self.load_older(&key, width);
        }
        if released {
            self.pick_replay_bar(&key);
        }
        if drawn {
            self.show_draft(&key);
        }
        if let Some(state) = pointer {
            self.ghosts(&key, state);
        }
        Task::none()
    }

    /// Asks for the bars before the oldest one when that is nearly on screen.
    fn load_older(&mut self, key: &ChartKey, width: f32) {
        let Some(cell) = self.cells.get_mut(key) else { return };
        if self.feed_connected && cell.data_source == DataSource::Live && !cell.loading_older {
            let (from, _) = cell.engine.time_scale.visible_range(cell.engine.display_bars_ref().len(), width);
            if from <= 20
                && let Some(oldest) = cell.all_bars().first().map(|b| b.time_ms)
            {
                cell.loading_older = true;
                if cell.full.is_some() {
                    self.replay_older(key, oldest);
                    return;
                }
                let command = FeedCommand::LoadOlderBars {
                    symbol: cell.engine.symbol.ticker.clone(),
                    tf: cell.engine.timeframe.clone(),
                    to_ms: oldest.saturating_sub(1),
                    limit: 1001,
                };
                self.send(command);
            }
        }
    }

    /// Shows the pointer of chart `from` on its linked charts.
    fn ghosts(&mut self, from: &ChartKey, state: Option<CrosshairState>) {
        let Some(tab) = self.doc.tab(&from.0) else { return };
        let mut targets: Vec<ChartKey> =
            tab.workspace.crosshair_targets(&from.1).iter().map(|c| (from.0.clone(), c.id.clone())).collect();
        // A popped-out chart and its grid are linked like two cells.
        for t in self.doc.windows.iter().flat_map(|w| w.tabs.iter()) {
            let Some((source, _)) = &t.popped else { continue };
            let other = if t.id == from.0 { source } else if *source == from.0 { &t.id } else { continue };
            let grid = self.doc.tab(source);
            if let Some(other) = self.doc.tab(other)
                && grid.is_some_and(|g| g.workspace.sync.get(SyncLink::Crosshair))
            {
                targets.extend(other.workspace.charts().iter().map(|c| (other.id.clone(), c.id.clone())));
            }
        }
        let symbol = self.cells.get(from).map(|c| c.engine.symbol.ticker.clone()).unwrap_or_default();
        let ghost = state.filter(|s| s.visible).and_then(|s| Some((s.time_ms?, s.price.filter(|_| s.pane_id == "main"))));
        if let Some(cell) = self.cells.get_mut(from) {
            cell.view_state.ghost = None;
        }
        for key in targets {
            if let Some(cell) = self.cells.get_mut(&key) {
                let next = ghost.map(|(t, p)| (t, zentra_workspace::window_sync::ghost_price(&cell.engine.symbol.ticker, &symbol, p)));
                if cell.view_state.ghost != next || cell.view_state.crosshair.visible {
                    cell.view_state.ghost = next;
                    cell.view_state.crosshair.visible = false;
                    cell.view_state.invalidate_overlay();
                }
            }
        }
    }

    fn pointer_moved(&mut self, window: window::Id, at: Point) {
        self.swap_moved(window, at);
        self.drawing_grab_moved(at);
        self.drag_tab(at);
        if let Some(last) = &mut self.dialog_grab {
            if let Some(last) = *last {
                self.dialog_offset += at - last;
            }
            *last = Some(at);
        }
        if let Some(place) = self.fav_grab.and(self.favorites_place()) {
            match self.fav_grab.flatten() {
                None => self.fav_grab = Some(Some(at - place)),
                Some(hold) => {
                    let to = self.favorites_inside(at - hold);
                    self.doc.rest.insert("favoritesBar".into(), json!([to.x, to.y]));
                }
            }
        }
        self.drag_favorite(at);
        if self.panel_grab == Some(window) {
            let total = self.sizes.get(&window).map_or(1440.0, |s| s.width);
            let least = if self.right_panel == RightPanel::Script { 400.0 } else { MIN_PANEL };
            let width = (total - at.x).clamp(least, (total - 244.0).max(least)).round();
            let key = panel_key(self.right_panel);
            let widths = self.doc.rest.entry("panelWidths").or_insert_with(|| json!({}));
            if !widths.is_object() {
                *widths = json!({});
            }
            widths[key] = json!(width);
        }
        self.journal_drag(window, at);
        if let Some(split) = &self.split
            && split.window == window
        {
            // From where the drag began, so a pointer past the smallest size comes back to its line.
            if let Some((from, tracks)) = split.start.clone() {
                let delta = match split.axis {
                    Axis::Columns => at.x - from.x,
                    Axis::Rows => at.y - from.y,
                };
                let (axis, index, length) = (split.axis, split.index, split.length);
                self.edit_workspace(|ws| {
                    ws.tracks = tracks;
                    ws.resize(axis, index, delta, length)
                });
            }
        }
        if self.wheel_window == Some(window) {
            self.wheel.pointer(at.x, at.y);
        }
    }

    fn handle_feed_event(&mut self, ev: FeedEvent) -> Task<Message> {
        match ev {
            FeedEvent::Connected(tx) => {
                self.feed_tx = Some(tx);
                self.subscribed.clear();
                self.watched.clear();
                self.orders_lost();
            }
            FeedEvent::PortsTaken(retry) => {
                self.ports_retry = Some(retry);
                self.last_error = Some(msg("error.ports_taken", "The old Zentra or another program is using the MetaTrader 5 ports, so this app stays disconnected. Close it, then press Try again.").into());
            }
            FeedEvent::Traded { id, result } => {
                self.order_result(id, result);
                self.poll_trading();
            }
            FeedEvent::Algo(event) => self.algo_event(event),
            FeedEvent::Snapshots(replies) => self.snapshot_replies(replies),
            FeedEvent::Deals { day, reply } => self.deals_reply(day, reply),
            FeedEvent::BacktestBars { number, reply } => {
                let reply = reply.map(|(bars, spec)| backtest_job::TerminalBars { bars: bars.into_iter().map(to_bar).collect(), spec });
                self.backtest_bars(number, reply);
            }
            FeedEvent::JournalDeals { number, reply } => return self.update_journal(journal_app::JournalMsg::Deals(number, reply)),
            FeedEvent::Fetched { key, instance, id, bars } => {
                let mut bars: Vec<Vec<Ohlcv>> = bars.into_iter().map(|b| b.into_iter().map(to_bar).collect()).collect();
                if instance == strategy_app::CANVAS {
                    strategy_app::chart::fetched(self, &key.1, id, bars.pop().unwrap_or_default());
                } else if instance.starts_with("script-") {
                    self.script_bars(key, instance, id, bars);
                } else if instance.starts_with(replay_app::FETCH) {
                    self.replay_bars(&key, &instance, id, bars);
                } else if let Some(tf) = instance.strip_prefix(MAGNIFIER) {
                    if let Some(cell) = self.cells.get_mut(&key) {
                        cell.view_state.drawings.cache.set_finer(tf, bars.pop().unwrap_or_default());
                        cell.view_state.invalidate_base();
                    }
                } else {
                    self.study_bars(key, instance, id, bars);
                }
            }
            FeedEvent::Status(status) => {
                let was = self.feed_connected;
                self.feed_connected = status.terminal_connected;
                if status.terminal_connected && !was {
                    self.last_error = None;
                    self.demo = false;
                    self.commit_drawings();
                    for chart in self.all_charts_mut() {
                        if let Some(Value::String(was)) = chart.rest.remove(BEFORE_DEMO)
                            && find_demo_spec(&chart.symbol).is_some()
                        {
                            chart.symbol = was;
                        }
                    }
                    // The canvas charts are built again, from the terminal's bars.
                    self.strategies.charts.drop_all();
                    // Every chart asks for its market again.
                    for cell in self.cells.values_mut() {
                        cell.want = Default::default();
                    }
                } else if !status.terminal_connected && was {
                    self.subscribed.clear();
                    self.orders_lost();
                    self.backtest_bars(u64::MAX, Err(backtest_job::NOT_CONNECTED.into()));
                    for cell in self.cells.values_mut() {
                        cell.pending_load = None;
                        cell.loading_older = false;
                        if cell.data_source == DataSource::Live {
                            cell.set_data_source(DataSource::DisconnectedReal);
                        }
                    }
                }
            }
            FeedEvent::Symbols(symbols) => {
                self.symbols_listed = true;
                if !symbols.is_empty() {
                    self.feed_symbols = symbols;
                }
            }
            FeedEvent::SymbolInfo(info) => {
                match self.feed_symbols.iter_mut().find(|s| s.name.eq_ignore_ascii_case(&info.name)) {
                    Some(existing) => *existing = info.clone(),
                    None => self.feed_symbols.push(info.clone()),
                }
                for cell in self.cells.values_mut() {
                    if cell.engine.symbol.ticker.eq_ignore_ascii_case(&info.name) {
                        cell.engine.symbol.price_precision = info.digits;
                        if info.point > 0.0 {
                            cell.engine.symbol.tick_size = info.point;
                        }
                        cell.view_state.invalidate_base();
                    }
                }
            }
            FeedEvent::Bars { symbol, tf, bars } => {
                let tf = normalize_timeframe(&tf);
                if bars.is_empty() {
                    return Task::none();
                }
                let info = self.resolve_symbol_info(&symbol);
                let bars: Vec<Ohlcv> = bars.into_iter().map(to_bar).collect();
                for cell in self.cells.values_mut() {
                    let matches = match &cell.pending_load {
                        Some((s, t)) => *s == symbol && *t == tf,
                        None => symbol == cell.engine.symbol.ticker && tf == cell.engine.timeframe,
                    };
                    if !matches {
                        continue;
                    }
                    cell.pending_load = None;
                    let real = matches!(cell.data_source, DataSource::Live | DataSource::DisconnectedReal);
                    let same = real && !cell.all_bars().is_empty() && symbol == cell.engine.symbol.ticker && tf == cell.engine.timeframe;
                    cell.engine.symbol = info.clone();
                    cell.engine.set_timeframe(&tf);
                    if same {
                        cell.reload_bars(bars.clone());
                    } else {
                        cell.apply_bars_and_fit(bars.clone());
                    }
                    cell.set_data_source(DataSource::Live);
                }
            }
            FeedEvent::OlderBars { symbol, tf, bars } => {
                let tf = normalize_timeframe(&tf);
                let bars: Vec<Ohlcv> = bars.into_iter().map(to_bar).collect();
                for cell in self.cells.values_mut() {
                    if symbol != cell.engine.symbol.ticker || tf != cell.engine.timeframe {
                        continue;
                    }
                    // A replaying chart asks for its own.
                    if cell.full.is_some() {
                        continue;
                    }
                    cell.loading_older = false;
                    if cell.engine.prepend_bars(bars.clone()) > 0 {
                        cell.refit();
                    }
                }
            }
            FeedEvent::LiveBar { symbol, tf, bar } => self.live_bar(&symbol, &tf, to_bar(bar)),
            FeedEvent::LiveBars(bars) => {
                for (symbol, tf, bar) in bars {
                    self.live_bar(&symbol, &tf, to_bar(bar));
                }
                self.poll_on_tick();
            }
            FeedEvent::TradeChanged => self.poll_trading(),
            FeedEvent::Error(err) => {
                for cell in self.cells.values_mut() {
                    cell.loading_older = false;
                }
                self.last_error = Some(err);
            }
            FeedEvent::BarsFailed { symbol, tf, error } => {
                // What was asked for did not come: a chart that wanted it keeps the market it shows.
                let tf = normalize_timeframe(&tf);
                let mut failed = Vec::new();
                for (key, cell) in &mut self.cells {
                    if !cell.pending_load.as_ref().is_some_and(|(s, t)| *s == symbol && normalize_timeframe(t) == tf) {
                        continue;
                    }
                    cell.pending_load = None;
                    if !cell.all_bars().is_empty() {
                        cell.want = (cell.engine.symbol.ticker.clone(), cell.engine.timeframe.clone());
                        failed.push((key.clone(), cell.want.clone()));
                    }
                }
                for (key, (symbol, timeframe)) in failed {
                    if let Some(c) = self.doc.tab_mut(&key.0).and_then(|t| t.workspace.chart_mut(&key.1)) {
                        c.symbol = symbol;
                        c.timeframe = timeframe;
                    }
                }
                self.last_error = Some(error);
            }
        }
        self.schedule_flush()
    }

    /// Real prices go only to charts that show real bars of that market.
    fn live_bar(&mut self, symbol: &str, tf: &str, bar: Ohlcv) {
        let tf = normalize_timeframe(tf);
        self.strategies.charts.live_bar(symbol, &tf, bar);
        self.stream_to_studies(symbol, &tf, bar);
        self.alert_tick(symbol, bar.close);
        for cell in self.cells.values_mut() {
            if cell.data_source != DataSource::Live
                || cell.all_bars().is_empty()
                || symbol != cell.engine.symbol.ticker
                || tf != cell.engine.timeframe
            {
                continue;
            }
            if let Some(full) = cell.away.as_mut().map(|a| &mut a.home).or(cell.full.as_mut()) {
                // Appears when the replay ends.
                match full.last_mut() {
                    Some(last) if bar.time_ms == last.time_ms => *last = bar,
                    Some(last) if bar.time_ms > last.time_ms => full.push(bar),
                    _ => {}
                }
                continue;
            }
            let since = cell.last_price_at.replace(Instant::now()).map_or(u128::MAX, |t| t.elapsed().as_millis());
            cell.view_state.glide_price(&mut cell.engine, bar, since);
            cell.live_dirty = true;
        }
    }

    /// Draws changed live bars now, or once the frame interval has passed.
    fn schedule_flush(&mut self) -> Task<Message> {
        let visible = self.visible_charts();
        if !self.strategies.charts.dirty() && !visible.iter().any(|k| self.cells.get(k).is_some_and(|c| c.live_dirty)) {
            return Task::none();
        }
        let elapsed = self.last_live_flush.map(|t| t.elapsed());
        // Heavy indicators slow the live frames down, never the pointer or an order.
        let interval = MIN_LIVE_INTERVAL.max(self.live_cost * 3);
        if elapsed.is_none_or(|e| e >= interval) {
            self.flush_live();
        } else if !self.flush_scheduled {
            self.flush_scheduled = true;
            let remaining = interval.saturating_sub(elapsed.unwrap_or_default());
            return Task::perform(async move { tokio::time::sleep(remaining).await }, |_| Message::FlushLiveFrame);
        }
        Task::none()
    }

    /// Hidden charts stay dirty and do no drawing work.
    fn flush_live(&mut self) {
        let start = Instant::now();
        let mut drawn = false;
        for key in self.visible_charts() {
            if let Some(cell) = self.cells.get_mut(&key)
                && std::mem::take(&mut cell.live_dirty)
            {
                cell.engine.recompute_indicators();
                cell.refit();
                drawn = true;
            }
        }
        drawn |= strategy_app::chart::flush(self);
        if drawn {
            self.run_studies(false);
            self.last_live_flush = Some(Instant::now());
            self.live_cost = start.elapsed();
            self.live_redraw_count += 1;
        }
    }

    /// The charts on screen.
    pub fn visible_charts(&self) -> Vec<ChartKey> {
        let mut out = Vec::new();
        for w in &self.doc.windows {
            if self.windows.get(&w.id).is_some_and(|id| self.minimized.contains(id)) {
                continue;
            }
            let tab = w.active_tab();
            out.extend(tab.workspace.visible(1.0, 1.0, 0.0).iter().map(|v| (tab.id.clone(), v.0.to_string())));
        }
        out
    }

    fn resolve_symbol_info(&self, ticker: &str) -> SymbolInfo {
        if let Some(m) = self.feed_symbols.iter().find(|s| s.name.eq_ignore_ascii_case(ticker)) {
            return SymbolInfo {
                ticker: m.name.clone(),
                description: m.description.clone(),
                exchange: Some("MT5".to_string()),
                price_precision: m.digits,
                tick_size: if m.point > 0.0 { m.point } else { 10f64.powi(-(m.digits as i32)) },
            };
        }
        demo_symbol_info(ticker)
    }

    fn refresh_active(&mut self) {
        if !self.doc.windows.iter().any(|w| w.id == self.focus) {
            self.focus = self.doc.windows[0].id.clone();
        }
        let tab = self.tab_id();
        let chart = self.doc.tab(&tab).map(|t| t.workspace.active().id.clone()).unwrap_or_default();
        let key = (tab, chart);
        if self.cells.contains_key(&key) {
            self.active = key;
        }
    }

    /// Makes the charts match the workspace document: the one place that creates, drops and
    /// loads charts.
    fn reconcile(&mut self) {
        let mut wanted = BTreeMap::new();
        for tab in self.doc.windows.iter().flat_map(|w| w.tabs.iter()) {
            // Charts a smaller grid keeps aside have no engine and no subscription.
            for chart in tab.workspace.charts() {
                wanted.insert((tab.id.clone(), chart.id.clone()), (chart.clone(), Cell::look_of(chart, &tab.workspace.rest)));
            }
        }
        self.cells.retain(|key, _| wanted.contains_key(key));
        let volume_off = self.doc.rest.get("volumeOff").cloned();
        let mut loads = Vec::new();
        for (key, (chart, look)) in wanted {
            let market = (chart.symbol.clone(), chart.timeframe.clone());
            if !self.cells.contains_key(&key) {
                let cell = Cell::new(self.resolve_symbol_info(&market.0), &market.1);
                self.cells.insert(key.clone(), cell);
            }
            // A new-tab page asks for no bars: it may never become a chart.
            if self.cells[&key].want != market && !self.doc.tab(&key.0).is_some_and(|t| t.home) {
                let info = self.resolve_symbol_info(&market.0);
                let (connected, demo) = (self.feed_connected, self.demo);
                let Some(cell) = self.cells.get_mut(&key) else { continue };
                let new_symbol = cell.want.0 != market.0;
                cell.want = market.clone();
                if new_symbol {
                    // A price range set by hand is of the market before.
                    cell.engine.price_scales.values_mut().for_each(|scale| scale.auto_scale = true);
                }
                if connected {
                    cell.pending_load = Some(market.clone());
                    loads.push((market.clone(), new_symbol));
                } else if demo {
                    cell.engine.symbol = demo_symbol_info(&market.0);
                    cell.engine.set_timeframe(&market.1);
                    cell.set_data_source(DataSource::Demo);
                    cell.apply_bars_and_fit(generate_demo_bars(&market.0, &market.1, 300));
                } else if cell.engine.symbol.ticker != info.ticker || cell.engine.timeframe != market.1 {
                    // Offline: old bars are not shown under a new name.
                    cell.engine.symbol = info;
                    cell.engine.set_timeframe(&market.1);
                    cell.set_data_source(DataSource::Empty);
                    cell.apply_bars_and_fit(Vec::new());
                }
            }
            let Some(cell) = self.cells.get_mut(&key) else { continue };
            cell.apply_look(look);
            // An older file has one switch for every chart.
            let off = chart.rest.get("volumeOff").or(volume_off.as_ref()) == Some(&json!(true));
            if cell.view_state.volume == off {
                cell.view_state.volume = !off;
                cell.view_state.invalidate_base();
            }
            if let Some(z) = chart.rest.get("volumeZ").and_then(serde_json::Value::as_f64) {
                cell.view_state.z.insert(zentra_chart::VOLUME.into(), z);
            }
            cell.apply_indicators(chart.rest.get("indicators"));
        }
        self.refresh_active();
        self.is_dark = !cell::is_light(self.workspace().rest.get("theme").and_then(Value::as_str));
        i18n::set_language(self.language());
        self.apply_replay();
        self.sync_replay_trading();
        self.load_drawings();

        // One subscription per market, ended by the last chart that leaves it.
        let mut sent = BTreeSet::new();
        for (market, new_symbol) in loads {
            if sent.insert(market.clone()) {
                let limit = self.bars_to_fetch();
                self.send(FeedCommand::LoadBars { symbol: market.0.clone(), tf: market.1, limit });
                if new_symbol {
                    self.send(FeedCommand::LoadInfo { symbol: market.0 });
                }
            }
        }
        if !self.feed_connected {
            return;
        }
        let live = |c: &Cell| {
            (c.data_source == DataSource::Live && c.pending_load.is_none())
                .then(|| (c.engine.symbol.ticker.clone(), c.engine.timeframe.clone()))
        };
        let (canvas, on_canvas) = self.strategies.charts.markets();
        let next: BTreeSet<(String, String)> = self.cells.values().filter_map(live).chain(canvas).collect();
        let watched: BTreeSet<(String, String)> = self.visible_charts().iter().filter_map(|k| live(self.cells.get(k)?)).chain(on_canvas).collect();
        for (symbol, tf) in self.subscribed.difference(&next) {
            self.send(FeedCommand::Unsubscribe { symbol: symbol.clone(), tf: tf.clone() });
        }
        for (symbol, tf) in next.difference(&self.subscribed) {
            self.send(FeedCommand::Subscribe { symbol: symbol.clone(), tf: tf.clone() });
        }
        if watched != self.watched {
            self.send(FeedCommand::Watch(watched.clone()));
        }
        self.subscribed = next;
        self.watched = watched;
    }

    pub fn favorites_bar(&self) -> bool {
        self.doc.rest.get("favoritesMode").and_then(Value::as_str) == Some("bar")
    }

    /// Where the favourites bar is drawn: only in bar mode and with a favourite to show, and
    /// inside the window even when its saved place came from a larger one.
    pub fn favorites_place(&self) -> Option<Point> {
        if !self.favorites_bar() || self.view_state.drawings.manager.settings.favourites.is_empty() {
            return None;
        }
        let saved = self.doc.rest.get("favoritesBar").and_then(Value::as_array);
        let at = |i: usize, default: f32| saved.and_then(|a| a.get(i)).and_then(Value::as_f64).map_or(default, |v| v as f32);
        // Until it is dragged: centred under the top of the charts.
        let middle = self.rail_width() + (self.grid_width.get() - self.favorites_width()) / 2.0;
        Some(self.favorites_inside(Point::new(at(0, middle), at(1, 37.0 + 8.0))))
    }

    fn favorites_width(&self) -> f32 {
        26.0 + FAV_STEP * self.view_state.drawings.manager.settings.favourites.len() as f32
    }

    fn favorites_inside(&self, at: Point) -> Point {
        let size = self.window_size(&self.focus);
        Point::new(at.x.min(size.width - self.favorites_width()).max(0.0), at.y.min(size.height - 38.0).max(0.0))
    }

    /// The held tool moves among its neighbours as soon as the pointer is past the middle of one.
    fn drag_favorite(&mut self, at: Point) {
        let Some(bar) = self.favorites_place() else { return };
        let Some(mut drag) = self.fav_drag.take() else { return };
        let from = *drag.from.get_or_insert(at.x);
        drag.moving |= (at.x - from).abs() >= 4.0;
        let (tool, moving) = (drag.tool, drag.moving);
        self.fav_drag = Some(drag);
        if !moving {
            return;
        }
        let list = &mut self.view_state.drawings.manager.settings.favourites;
        let Some(now) = list.iter().position(|t| t == tool) else { return };
        // The buttons start after the bar's edge and its grip.
        let past = |i: &usize| *i != now && at.x >= bar.x + 24.0 + FAV_STEP * *i as f32 + 15.0;
        let to = (0..list.len()).filter(past).count();
        let tool = list.remove(now);
        list.insert(to, tool);
    }

    pub fn language(&self) -> &str {
        self.doc.rest.get("language").and_then(Value::as_str).unwrap_or("en")
    }

    /// Runs after every message: follows the workspace, shares drawings and schedules saving.
    fn after_update(&mut self) -> Task<Message> {
        self.follow_picker();
        self.follow_strategies();
        self.commit_drawings();
        self.follow_tool_tab();
        self.reconcile();
        self.feed_magnifiers(reference::is_custom());
        // Magnet, keep drawing, templates and the armed tool belong to every chart: taken from
        // the chart in use, given to one that has just become it.
        if self.synced == self.active {
            self.draw_settings = self.view_state.drawings.manager.settings.clone();
            self.draw_tool = self.view_state.drawings.manager.tool();
        }
        self.synced = self.active.clone();
        for (key, cell) in &mut self.cells {
            let titled = self.doc.tab(&key.0).is_some_and(|t| t.workspace.corner() != key.1);
            if cell.view_state.titled != titled {
                cell.view_state.titled = titled;
                cell.view_state.invalidate_overlay();
            }
            cell.view_state.drawings.manager.settings.clone_from(&self.draw_settings);
            if cell.view_state.drawings.manager.tool() != self.draw_tool {
                cell.view_state.drawings.set_tool(self.draw_tool);
            }
        }
        let windows = self.open_windows();
        self.follow_scale();
        let editor = self.after_drawing_update();
        self.run_studies(false);
        self.follow_scripts();
        self.run_scripts();
        self.draw_marks();
        self.journal_apply_range();
        self.agent_log();
        let mut tasks = vec![windows, editor, self.journal_after(), self.backtest_after(), self.follow_taskbar()];
        // A copy of the document that differs is what still has to be written.
        if self.doc != self.seen_doc {
            self.seen_doc = self.doc.clone();
            // One save waits at a time: changes that keep coming must not push it away.
            if !self.save_waiting {
                tasks.push(self.schedule_save(Duration::from_millis(500)));
            }
        }
        Task::batch(tasks)
    }

    fn schedule_save(&mut self, after: Duration) -> Task<Message> {
        self.save_waiting = true;
        self.save_generation += 1;
        let generation = self.save_generation;
        Task::perform(async move { tokio::time::sleep(after).await }, move |_| Message::SaveWorkspace(generation))
    }

    fn save_workspace(&mut self) -> Task<Message> {
        match self.workspace_file.write(&self.doc.save()) {
            Ok(()) => Task::none(),
            Err(e) => {
                self.last_error = Some(format!("{}: {e}", msg("error.workspace.save", "Could not save the workspace")));
                self.schedule_save(Duration::from_secs(5))
            }
        }
    }

    /// Saves everything. False when some of it could not be: `last_error` says what.
    fn save_all(&mut self) -> bool {
        self.commit_drawings();
        let drawings = self.save_drawings();
        let workspace = self.workspace_file.write(&self.doc.save());
        if let Err(e) = &workspace {
            self.last_error = Some(format!("{}: {e}", msg("error.workspace.save", "Could not save the workspace")));
        }
        self.scripts.write_drafts();
        let journal = self.journal.save_now();
        if !journal {
            self.last_error.clone_from(&self.journal.save_error);
        }
        // The last price each alert saw: one crossed while the app is away fires on the next tick.
        let alerts = self.save_alerts();
        if let Err(e) = &alerts {
            self.last_error = Some(format!("{}: {e}", msg("error.alerts.save", "Could not save the price alerts")));
        }
        drawings && workspace.is_ok() && journal && alerts.is_ok()
    }

    /// Saves everything and ends the app. A failed save is shown once before giving up.
    fn close(&mut self) -> Task<Message> {
        if self.save_all() || std::mem::replace(&mut self.close_warned, true) {
            iced::exit()
        } else {
            Task::none()
        }
    }
}

pub(crate) fn save_screenshot(path: &std::path::Path, shot: &window::Screenshot) {
    let (w, h) = (shot.size.width, shot.size.height);
    let near = |px: &[u8], c: [u8; 3]| (0..3).all(|i| px[i].abs_diff(c[i]) <= 12);
    let pixels = shot.rgba.as_chunks::<4>().0;
    let bull = pixels.iter().filter(|p| near(*p, [0x26, 0xa6, 0x9a])).count();
    let bear = pixels.iter().filter(|p| near(*p, [0xef, 0x53, 0x50])).count();
    if let Ok(file) = std::fs::File::create(path) {
        let mut enc = png::Encoder::new(file, w, h);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        if let Ok(mut writer) = enc.write_header() {
            let _ = writer.write_image_data(&shot.rgba);
        }
    }
    println!("SCREENSHOT_SAVED path={} size={w}x{h} bull={bull} bear={bear}", path.display());
}
