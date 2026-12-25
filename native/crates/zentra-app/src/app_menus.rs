//! The state behind the menus, dialogs and the new tab page.

use super::typing::Picker;
use iced::{Color, Point, Size, Task, window};
use serde_json::{Value, json};
use zentra_workspace::presets::Library;
use zentra_workspace::workspace::SyncLink;

use super::prefs::PrefMsg;
use super::dialogs::DialogMsg;
use super::{App, Menu, Message, RightPanel, Sub};
use super::replay_app::{ReplayCommand, ReplayMsg};
use super::trade_app::{Field, Section, TradeMsg};
use zentra_trading::paper::Side;

const TEMPLATES: &str = "indicatorTemplates";
pub(super) const FAVORITES: &str = "favoriteSymbols";
pub(super) const TIMEFRAMES: &str = "timeframeFavorites";
pub(super) const INDICATORS: &str = "indicatorFavorites";

impl App {
    /// The size of a window, by its workspace id.
    pub fn window_size(&self, window: &str) -> Size {
        self.windows.get(window).and_then(|id| self.sizes.get(id)).copied().unwrap_or(Size::new(1440.0, 900.0))
    }

    /// The saved layouts, as last read.
    pub fn library(&self) -> Library {
        Library::read(self.layouts_memory.as_deref())
    }

    /// Reads the layouts file once a menu or page wants to list it.
    pub(super) fn read_library(&mut self) {
        if self.layouts_memory.is_none()
            && let Ok(Some(raw)) = self.layouts_file.read()
        {
            self.layouts_memory = Some(raw);
        }
    }

    fn list(&self, key: &str) -> Vec<String> {
        let list = self.doc.rest.get(key).and_then(Value::as_array).into_iter().flatten();
        list.filter_map(|v| v.as_str().map(str::to_string)).collect()
    }

    /// The starred timeframes, shortest first.
    pub fn favorite_timeframes(&self) -> Vec<String> {
        let mut list = self.list(TIMEFRAMES);
        list.sort_by_key(|t| zentra_core::timeframe_to_ms(t));
        list.dedup();
        list
    }

    pub fn favorite_indicators(&self) -> Vec<String> {
        self.list(INDICATORS)
    }

    pub fn favorite_symbols(&self) -> Vec<String> {
        self.list(FAVORITES)
    }

    pub fn templates(&self) -> Vec<String> {
        self.doc.rest.get(TEMPLATES).and_then(Value::as_object).map(|m| m.keys().cloned().collect()).unwrap_or_default()
    }

    /// Whether a new drawing is also put on the tab's charts of other symbols. The charts of one
    /// symbol always share theirs.
    pub fn sync_drawings(&self) -> bool {
        self.workspace().sync.get(SyncLink::Drawings)
    }

    pub(super) fn open_submenu(&mut self, sub: Sub) {
        self.submenu = (self.submenu != Some(sub)).then_some(sub);
        if sub == Sub::Presets {
            self.read_library();
        }
    }

    pub(super) fn toggle_drawing_sync(&mut self) {
        let next = !self.sync_drawings();
        self.commit_drawings();
        if let Some(tab) = self.doc.tab_mut(&self.active.0) {
            tab.workspace.sync.set(SyncLink::Drawings, next);
        }
        for cell in self.cells.values_mut() {
            cell.view_state.visitor = None;
        }
    }

    /// Stars `item` in the list saved under `key`, or takes its star away.
    pub(super) fn favorite(&mut self, key: &str, item: String) {
        let mut list = self.list(key);
        match list.iter().position(|t| *t == item) {
            Some(at) => {
                list.remove(at);
            }
            None => list.push(item),
        }
        self.doc.rest.insert(key.into(), json!(list));
    }

    pub(super) fn save_template(&mut self) {
        let Some(name) = self.template_name.as_deref().map(str::trim).filter(|n| !n.is_empty()).map(str::to_string) else { return };
        let template = json!({
            "indicators": self.indicator_list(),
            "volumeOff": !self.view_state.volume,
            "volumeZ": self.view_state.z_of(zentra_chart::VOLUME),
        });
        let all = self.doc.rest.entry(TEMPLATES).or_insert_with(|| json!({}));
        if !all.is_object() {
            *all = json!({});
        }
        all[name] = template;
        self.template_name = None;
    }

    pub(super) fn apply_template(&mut self, name: &str) {
        self.menu = None;
        let Some(saved) = self.doc.rest.get(TEMPLATES).and_then(|t| t.get(name)).cloned() else { return };
        self.edit_chart(|rest| match saved {
            Value::Object(parts) => rest.extend(parts),
            // An older template is only the list and leaves volume as it is.
            list => _ = rest.insert("indicators".into(), list),
        });
    }

    pub(super) fn load_preset(&mut self, name: String) {
        self.menu = None;
        let tab = self.tab_id();
        self.doc.fill(&tab, None);
        let shown = self.dialog.take();
        self.update_dialog(DialogMsg::OpenLayouts);
        self.update_dialog(DialogMsg::LayoutLoad(name));
        self.dialog = shown;
    }

    pub(super) fn remove_indicators(&mut self) {
        if self.view_state.volume {
            let _ = self.handle(Message::ToggleVolume);
        }
        for (instance, _, _) in self.shown_indicators() {
            self.remove_indicator(&instance);
        }
        self.refit();
        self.store_indicators();
    }

    /// Saves a picture of the window to the Downloads folder, or the temporary one in a demo.
    pub(super) fn download_screenshot(&mut self) -> Task<Message> {
        self.menu = None;
        let dir = self.downloads_dir();
        let name = format!("zentra-{}-{}.png", self.engine.symbol.ticker, self.trading.now());
        let path = dir.join(name.replace(['\\', '/', ':'], "_"));
        let id = self.windows.get(&self.focus).copied();
        match id {
            // A moment for the menu to close.
            Some(id) => Task::perform(async { tokio::time::sleep(std::time::Duration::from_millis(200)).await }, move |_| {
                Message::Shoot(id, path.clone())
            }),
            None => Task::none(),
        }
    }

    pub(super) fn shoot(id: window::Id, path: std::path::PathBuf) -> Task<Message> {
        window::screenshot(id).map(move |shot| Message::Shot(path.clone(), shot))
    }

    /// Where the pointer is in the focused window.
    pub(super) fn pointer_at(&self) -> Point {
        self.windows.get(&self.focus).and_then(|w| self.pointer.get(w)).copied().unwrap_or(Point::new(200.0, 200.0))
    }

    /// Escape closes the layers that are not menus or forms. True when one was open.
    pub(super) fn dismiss_top(&mut self) -> bool {
        if self.platform_ask.take().is_some() {
            return true;
        }
        if self.trading.size_edit.take().is_some() || self.template_name.take().is_some() || self.goto_input.take().is_some() || self.submenu.take().is_some() {
            return true;
        }
        if self.backtest.save_preset.take().is_some() {
            return true;
        }
        if self.backtest.setup.is_some() {
            let _ = self.update_backtest(crate::state::backtest_app::BacktestMsg::CloseSetup(false, false));
            return true;
        }
        if self.typing.timeframe.take().is_some() || (self.menu.is_none() && self.dialog.is_none() && self.typing.picker.take().is_some()) {
            return true;
        }
        false
    }

    /// Opens the screen a reference picture shows, for `--demo-reference --open`.
    pub(crate) fn open_screen(&mut self, name: &str) {
        use zentra_drawings::{Anchor, Drawing, Group};
        let menu = |app: &mut App, menu: Menu, x: f32, y: f32| {
            app.menu = Some(menu);
            app.menu_at = Point::new(x, y);
        };
        let sub = |app: &mut App, s: Sub| {
            menu(app, Menu::More, 390.0, 55.0);
            app.submenu = Some(s);
        };
        let flyout = |app: &mut App, g: Group| app.drawing_ui.open_group = Some(g);
        match name {
            name if name.starts_with("62-") => super::strategy_app::screen(self, name),
            // The popover as it looks with agents allowed; a picture run never opens a port.
            "agent-chip" => (self.agent.enabled, self.agent.popover) = (true, true),
            "02" => self.typing.picker = Some(Picker::Symbols),
            "03" => menu(self, Menu::Timeframe, 154.0, 55.0),
            "02-timeframe" => self.typing.timeframe = Some("90".into()),
            "04" => self.typing.picker = Some(Picker::Indicators),
            "04-builtin" => {
                self.typing.picker = Some(Picker::Indicators);
                self.indicator_builtin = true;
            }
            "05" => menu(self, Menu::More, 390.0, 55.0),
            "06-layout" => sub(self, Sub::Layout),
            "06-style" => sub(self, Sub::Style),
            "07-alerts" => sub(self, Sub::Alerts),
            "07-templates" => sub(self, Sub::Templates),
            "08" => sub(self, Sub::Presets),
            "09" => {
                for _ in 0..2 {
                    let _ = self.update(Message::AddIndicator("aroon".into()));
                }
            }
            "10-lines" => flyout(self, Group::Lines),
            "10-fibonacci" => flyout(self, Group::Fibonacci),
            "10-patterns" => flyout(self, Group::Patterns),
            "10-measurements" => flyout(self, Group::Trading),
            "10-shapes" => flyout(self, Group::Shapes),
            "10-text" => flyout(self, Group::Annotations),
            "10-icons" => flyout(self, Group::Icons),
            "20" => menu(self, Menu::Price(Some(1.0915f64.to_bits())), 696.0, 268.0),
            "21" => menu(self, Menu::Axis("main".into()), 1414.0, 308.0),
            // Starred timeframes on the bar, and the list with its stars.
            "05-stars" => {
                self.doc.rest.insert(TIMEFRAMES.into(), json!(["D", "240", "60", "15", "5", "1", "15S"]));
                menu(self, Menu::Timeframe, 0.0, 0.0);
            }
            "favbar" => {
                self.doc.rest.insert("favoritesMode".into(), "bar".into());
                self.view_state.drawings.manager.settings.favourites = vec!["trendline".into(), "hline".into(), "fib-retracement".into(), "rect".into()];
            }
            "21l" | "21v" => {
                menu(self, Menu::Axis("main".into()), 1414.0, 308.0);
                self.submenu = Some(if name == "21l" { Sub::Labels } else { Sub::Levels });
            }
            "22" | "23" => {
                // Thu 17 Dec 2026 10:00 and Sat 19 Dec 09:00 UTC.
                let at = |time_ms, price| Anchor { time_ms, price };
                let mut line = Drawing::new("trendline", vec![at(1_797_501_600_000, 1.09553), at(1_797_670_800_000, 1.09108)]);
                // The picture's line is thin and cyan.
                (line.style.color, line.style.line_width) = (Some("#2dbdf7".into()), Some(1.0));
                if let Some(id) = self.view_state.drawings.manager.add(line, None) {
                    self.view_state.drawings.manager.select(Some(&id));
                }
                if name == "23" {
                    menu(self, Menu::Price(Some(1.0915f64.to_bits())), 546.0, 368.0);
                }
            }
            "61-script" | "61-script-strategy" | "61-script-menu" | "61-script-full" => self.script_screen(name),
            "24" => self.right_panel = RightPanel::Objects,
            "25" => self.right_panel = RightPanel::DataWindow,
            "40" | "41" | "42" | "43" => self.trade_screen(name),
            // No reference picture: a stop held by the pointer, beside the bid and ask, in R.
            "tags" | "tags-target" => {
                self.update_trade(TradeMsg::Sizing(zentra_trading::sizing::Mode::RiskPercent));
                self.update_trade(TradeMsg::Display(super::trade_app::DisplayKey::LineValues, serde_json::json!("r")));
                self.update_trade(TradeMsg::Lines(zentra_trading::paper::Side::Buy));
                self.update_trade(TradeMsg::Field(Field::Tp, "1.09".into()));
                self.set_config("bidAskLines", serde_json::json!(true));
                let key = self.active.clone();
                if name == "tags" {
                    self.mark_input(key.clone(), zentra_chart::MarkInput::Down { key: "k:entry".into(), part: "send", price: 1.08 });
                    self.mark_input(key, zentra_chart::MarkInput::Move { price: 1.0777, dy: 40.0, per_px: 0.0001 });
                }
            }
            "70" | "71" | "72" => {
                let _ = self.update(Message::ToggleTheme);
                match name {
                    "70" => self.open_screen("30"),
                    "72" => self.trade_screen("40"),
                    _ => {}
                }
            }
            "44" => self.update_trade(TradeMsg::Bar(Side::Sell)),
            "45" | "46" | "46-goto" | "46-interval" | "46-date" => self.replay_screen(name),
            // With `--demo-tool`: the toolbar's small popovers.
            "drawing-inputs" | "drawing-style" => {
                use crate::state::drawing_app::{DrawingMsg, Tab};
                let tab = if name == "drawing-inputs" { Tab::Inputs } else { Tab::Style };
                for m in [DrawingMsg::OpenSettings, DrawingMsg::SettingsTab(tab)] {
                    let _ = self.update(Message::Drawing(m));
                }
            }
            "pop-choice" | "pop-levels" | "pop-size" | "pop-mach" | "pop-count" | "pop-width" | "pop-line" | "pop-more" => {
                use crate::state::drawing_app::{DrawingMsg, Popover};
                let which = match name {
                    "pop-size" => Popover::Size,
                    "pop-mach" => Popover::Mach,
                    "pop-count" => Popover::Count,
                    "pop-width" => Popover::Width,
                    "pop-line" => Popover::Line,
                    "pop-more" => Popover::More,
                    "pop-levels" => Popover::TextSize,
                    _ => Popover::Choice,
                };
                let _ = self.update(Message::Drawing(DrawingMsg::Popover(which)));
            }
            "orders" => {
                self.trade_screen("40");
                self.update_trade(TradeMsg::List(true));
            }
            "account" => {
                self.replay_screen("46");
                self.right_panel = RightPanel::Account;
            }
            _ if name.starts_with("60-") => self.backtest_screen(name),
            "platform-menu" => menu(self, Menu::Platform, 0.0, 0.0),
            "platform-ask" => self.platform_ask = Some((zentra_workspace::platform::Platform::Crypto, 1)),
            "35" => menu(self, Menu::Account, 1300.0, 18.0),
            "36" => {
                let window = self.focus.clone();
                self.doc.add_home(&window);
            }
            "30" => self.update_dialog(DialogMsg::OpenChart),
            "31a" | "31t" | "31s" | "32" | "33" | "33-custom" => {
                self.update_dialog(DialogMsg::OpenChart);
                self.update_dialog(DialogMsg::Pref(match name {
                    "31a" => PrefMsg::Tab(1),
                    "31t" => PrefMsg::Tab(2),
                    "31s" => PrefMsg::Tab(3),
                    "32" => PrefMsg::Open("priceStyle"),
                    "33" | "33-custom" => PrefMsg::Open("candles.up"),
                    _ => PrefMsg::Tab(0),
                }));
                if name == "33-custom" {
                    self.follow_picker();
                    let _ = self.update_colours(super::colour_app::ColourMsg::Custom(Color::from_rgb8(0x6f, 0xbf, 0xa8)));
                }
            }
            // The Journal: 50 overview, 51-* the other pages, 52 an open trade, 73 the light look.
            "50" | "73" | "51-calendar" | "51-reports" | "51-trades" | "52" => {
                use super::journal_app::{JournalMsg, Tab};
                if name == "73" && self.is_dark {
                    let _ = self.handle(Message::ToggleTheme);
                }
                self.right_panel = RightPanel::Journal;
                let _ = self.journal_after();
                let tab = match name {
                    "51-calendar" => Tab::Calendar,
                    "51-reports" => Tab::Reports,
                    "51-trades" | "52" => Tab::Trades,
                    _ => Tab::Overview,
                };
                let _ = self.update_journal(JournalMsg::Tab(tab));
                if name == "52" {
                    let key = self.journal.shown.get(2).map(|&i| self.journal.trades[i].key.clone());
                    let _ = self.update_journal(JournalMsg::Select(key));
                }
            }
            // No reference pictures: the message about taken ports and the import's four states.
            "ports" => {
                let (retry, _) = tokio::sync::mpsc::channel(1);
                let _ = self.update(Message::Feed(crate::feed::FeedEvent::PortsTaken(retry)));
            }
            "import-ask" | "import-ready" | "import-done" | "import-failed" => {
                use super::import_app::ImportDialog;
                let report = super::old_data::Report {
                    lost: vec![("indicator".into(), "Example".into(), 2)],
                    web: vec!["zentra.settings".into()],
                    charts: 4,
                    drawings: 12,
                    journal: true,
                    ..Default::default()
                };
                self.dialog = Some(super::dialogs::Dialog::Import(match name {
                    "import-ask" => ImportDialog::Ask,
                    "import-ready" => ImportDialog::Ready(report),
                    "import-done" => ImportDialog::Done(report),
                    _ => ImportDialog::Failed("journal.json: access denied".into()),
                }));
            }
            "settings-advanced" | "settings-agents" | "settings-about" => {
                self.update_dialog(DialogMsg::OpenChart);
                self.update_dialog(DialogMsg::Pref(PrefMsg::Tab(if name == "settings-about" { 4 } else { 1 })));
            }
            "legend" | "legend-volume" | "legend-move" => {
                for id in ["ema", "rsi", "aroon"] {
                    let _ = self.handle(Message::AddIndicator(id.into()));
                }
                let first = self.shown_indicators().into_iter().find(|i| i.0.starts_with("ema")).map(|i| i.0);
                let row = if name != "legend-volume" { first.clone().unwrap_or_default() } else { super::legend_app::VOLUME.into() };
                self.legend_hover = Some((self.active.clone(), row));
                if name == "legend-move" {
                    self.legend_move = self.legend_hover.clone();
                }
                if name == "legend-volume" {
                    self.update_dialog(DialogMsg::OpenVolume);
                    self.toggle_indicator(&first.unwrap_or_default());
                }
            }
            other if other.starts_with("indicator-") => {
                let id = other.trim_start_matches("indicator-");
                let _ = self.handle(Message::AddIndicator(id.into()));
                let added = self.shown_indicators().pop().map(|i| i.0);
                self.update_dialog(DialogMsg::OpenIndicator(added.unwrap_or_default()));
            }
            _ => eprintln!("unknown screen {name}"),
        }
    }

    /// The Trade panel's pictures: their chart is scaled to the bars beside the panel.
    fn trade_screen(&mut self, name: &str) {
        let _ = self.update(Message::ToggleRightPanel(RightPanel::Trade));
        match name {
            "41" => {
                self.update_trade(TradeMsg::Pending(true));
                self.update_trade(TradeMsg::Field(Field::Price, "1.07904".into()));
            }
            "42" => self.update_trade(TradeMsg::ToggleSection(Section::Guards)),
            "43" => {
                self.update_trade(TradeMsg::ToggleSection(Section::Guards));
                self.update_trade(TradeMsg::SizeMenu(true));
            }
            _ => {}
        }
        let scale = self.engine.price_scale_mut("main");
        (scale.auto_scale, scale.min, scale.max) = (false, 1.076_091, 1.097_707);
        self.view_state.invalidate_base();
    }

    /// Replay, before and after a start bar.
    fn replay_screen(&mut self, name: &str) {
        let _ = self.update(Message::Replay(ReplayMsg::Command(ReplayCommand::Toggle)));
        let tab = self.tab_id();
        if let Some(r) = self.doc.tab_mut(&tab).and_then(|t| t.replay.as_mut()) {
            r.interval = "1";
        }
        if name == "45" {
            return;
        }
        // Sat 19 Dec 2026 09:00 UTC, the picture's start bar.
        let times = self.replay_times(&tab);
        if let Some(r) = self.doc.tab_mut(&tab).and_then(|t| t.replay.as_mut()) {
            r.pick(1_797_670_800_000 + 3_599_999, &times);
        }
        self.replay_restarted(&tab);
        let _ = self.after_update();
        let scale = self.engine.price_scale_mut("main");
        scale.auto_scale = true;
        self.refit();
        match name {
            "46-goto" => self.menu = Some(Menu::Goto),
            "46-interval" => self.menu = Some(Menu::Interval),
            "46-date" => self.update_replay(ReplayMsg::GoToAsk),
            _ => {}
        }
    }
}

