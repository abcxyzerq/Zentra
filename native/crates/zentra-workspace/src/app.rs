//! Every window, tab and chart of the app, the settings they share, and the one saved document.

use std::collections::BTreeMap;

use serde_json::{Map, Value, json};

use crate::grid::LayoutId;
use crate::replay::Replay;
use crate::workspace::{Popped, Workspace, merge_style, shared_style};
use crate::{object, text};

/// How many closed tabs can be reopened.
const CLOSED_MAX: usize = 20;
/// On a new-tab page: the tab it was opened from.
const FROM: &str = "from";

#[derive(Debug, Clone, PartialEq)]
pub struct Tab {
    pub id: String,
    /// The user's name for it; `None` shows the symbol.
    pub name: Option<String>,
    /// A tool's tab: the panel id filling it.
    pub tool: Option<String>,
    /// A new-tab page that has not picked anything yet; it is not saved.
    pub home: bool,
    pub workspace: Workspace,
    /// The open replay, if any. Not saved: each tab replays by itself while it lives.
    pub replay: Option<Replay>,
    /// The chart this tab holds came out of another tab's grid: its id and how to put it back.
    /// Not saved: after a restart the window closes like any other.
    pub popped: Option<(String, Popped)>,
    pub rest: Map<String, Value>,
}

/// A window's tabs. Never empty, and only this crate can change how many there are.
#[derive(Debug, Clone, PartialEq)]
pub struct Tabs(Vec<Tab>);

impl std::ops::Deref for Tabs {
    type Target = [Tab];
    fn deref(&self) -> &[Tab] {
        &self.0
    }
}

impl std::ops::DerefMut for Tabs {
    fn deref_mut(&mut self) -> &mut [Tab] {
        &mut self.0
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Window {
    pub id: String,
    pub tabs: Tabs,
    pub active: usize,
    pub rest: Map<String, Value>,
}

impl Window {
    pub fn active_tab(&self) -> &Tab {
        &self.tabs[self.active.min(self.tabs.len() - 1)]
    }
}

/// One set of settings for every chart of every tab and window.
#[derive(Debug, Clone, PartialEq)]
pub struct SharedSettings {
    pub theme: String,
    pub timezone: String,
    pub price_style: String,
    pub config: Map<String, Value>,
    pub prefs: Map<String, Value>,
}

/// Chart fields that make up the status line preferences.
const PREF_KEYS: [&str; 5] = ["watermark", "replayWatermark", "indicatorTitles", "indicatorValues", "statuslineParts"];

impl SharedSettings {
    fn take(ws: &Workspace) -> Self {
        let chart = ws.active();
        Self {
            theme: text(ws.rest.get("theme")).unwrap_or_else(|| "quiet-dark".into()),
            timezone: text(ws.rest.get("timezone")).unwrap_or_else(|| "Etc/UTC".into()),
            price_style: text(chart.rest.get("priceStyle")).unwrap_or_else(|| "candlestick".into()),
            config: shared_style(&chart.rest),
            prefs: PREF_KEYS.iter().filter_map(|&k| Some((k.to_string(), chart.rest.get(k)?.clone()))).collect(),
        }
    }

    fn apply(&self, ws: &mut Workspace) -> bool {
        let before = ws.clone();
        ws.rest.insert("theme".into(), json!(self.theme));
        ws.rest.insert("timezone".into(), json!(self.timezone));
        for chart in ws.all_charts_mut() {
            chart.rest.insert("priceStyle".into(), json!(self.price_style));
            merge_style(&mut chart.rest, &self.config);
            for (k, v) in &self.prefs {
                chart.rest.insert(k.clone(), v.clone());
            }
        }
        *ws != before
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct App {
    /// The first is the main window.
    pub windows: Vec<Window>,
    closed: Vec<Tab>,
    shared: Option<SharedSettings>,
    next_id: u64,
    pub rest: Map<String, Value>,
}

/// What loading found. When `damaged`, the caller copies the file before saving over it.
#[derive(Debug, Clone)]
pub struct Loaded {
    pub app: App,
    pub damaged: bool,
}

impl Default for App {
    fn default() -> Self {
        Self::on("EURUSD")
    }
}

impl App {
    /// One tab with one chart of `symbol`.
    fn on(symbol: &str) -> Self {
        let tab = Tab::chart("main", Workspace::new(symbol, "60"));
        let window = Window { id: "main".into(), tabs: Tabs(vec![tab]), active: 0, rest: Map::new() };
        Self { windows: vec![window], closed: Vec::new(), shared: None, next_id: 1, rest: Map::new() }
    }
}

impl Tab {
    pub fn chart(id: &str, workspace: Workspace) -> Self {
        Self { id: id.into(), name: None, tool: None, home: false, workspace, replay: None, popped: None, rest: Map::new() }
    }

    fn from_value(v: &Value, tools: &[&str]) -> Option<Self> {
        let mut rest = object(Some(v));
        let id = text(rest.remove("id").as_ref()).filter(|i| i.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit()))?;
        let name = text(rest.remove("name").as_ref());
        let tool = text(rest.remove("tool").as_ref()).filter(|t| tools.contains(&t.as_str()));
        let workspace = Workspace::from_value(&rest.remove("state").unwrap_or(Value::Null));
        Some(Self { id, name, tool, home: false, workspace, replay: None, popped: None, rest })
    }

    fn to_value(&self) -> Value {
        let mut m = self.rest.clone();
        m.insert("id".into(), json!(self.id));
        if let Some(n) = &self.name {
            m.insert("name".into(), json!(n));
        }
        if let Some(t) = &self.tool {
            m.insert("tool".into(), json!(t));
        }
        m.insert("state".into(), self.workspace.to_value());
        Value::Object(m)
    }
}

/// The saved tab list of the earlier app: its ids, the one in front and each tool tab's tool.
pub fn read_tab_list(raw: Option<&str>, tools: &[&str]) -> (String, Vec<String>, BTreeMap<String, String>) {
    let v: Value = raw.and_then(|r| serde_json::from_str(r).ok()).unwrap_or(Value::Null);
    let ids: Vec<String> = crate::strings(v.get("tabs"))
        .into_iter()
        .filter(|i| !i.is_empty() && i.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit()))
        .collect();
    let Some(first) = ids.first().cloned() else {
        return ("main".into(), vec!["main".into()], BTreeMap::new());
    };
    let kinds = object(v.get("tools"))
        .into_iter()
        .filter_map(|(id, t)| Some((id, t.as_str().filter(|t| tools.contains(t))?.to_string())))
        .collect();
    let active = text(v.get("active")).filter(|a| ids.contains(a)).unwrap_or(first);
    (active, ids, kinds)
}

impl App {
    fn find(&self, id: &str) -> Option<(usize, usize)> {
        self.windows.iter().enumerate().find_map(|(w, win)| Some((w, win.tabs.iter().position(|t| t.id == id)?)))
    }

    pub fn tab(&self, id: &str) -> Option<&Tab> {
        self.find(id).map(|(w, t)| &self.windows[w].tabs[t])
    }

    pub fn can_reopen(&self) -> bool {
        !self.closed.is_empty()
    }

    pub fn tab_mut(&mut self, id: &str) -> Option<&mut Tab> {
        let (w, t) = self.find(id)?;
        Some(&mut self.windows[w].tabs[t])
    }

    fn new_id(&mut self, prefix: &str) -> String {
        loop {
            let id = format!("{prefix}{}", self.next_id);
            self.next_id += 1;
            let used = self.find(&id).is_some() || self.windows.iter().any(|w| w.id == id) || self.closed.iter().any(|t| t.id == id);
            if !used {
                return id;
            }
        }
    }

    /// Opens a chart tab on the market of the window's active tab, and brings it to front.
    pub fn add_tab(&mut self, window: &str) -> Option<String> {
        let at = self.windows.iter().position(|w| w.id == window)?;
        let seed = self.windows[at].active_tab().workspace.active();
        let mut ws = Workspace::new(&seed.symbol, &seed.timeframe);
        if let Some(s) = &self.shared {
            s.apply(&mut ws);
        }
        let id = self.new_id("t");
        let win = &mut self.windows[at];
        win.tabs.0.push(Tab::chart(&id, ws));
        win.active = win.tabs.len() - 1;
        Some(id)
    }

    /// Opens a new-tab page in front. It is seeded with the market of the tab it was opened from.
    pub fn add_home(&mut self, window: &str) -> Option<String> {
        let before = self.windows.iter().find(|w| w.id == window)?.active_tab();
        let from = if before.home { before.rest.get(FROM).cloned() } else { Some(json!(before.id)) };
        let id = self.add_tab(window)?;
        let tab = self.tab_mut(&id)?;
        tab.home = true;
        tab.rest.extend(from.map(|f| (FROM.to_string(), f)));
        Some(id)
    }

    /// Turns a new-tab page into a chart, or into the tool with this panel id.
    pub fn fill(&mut self, id: &str, tool: Option<&str>) -> bool {
        let Some(tab) = self.tab_mut(id).filter(|t| t.home) else { return false };
        tab.home = false;
        tab.tool = tool.map(str::to_string);
        tab.rest.remove(FROM);
        true
    }

    /// Turns a tool's tab back into the new-tab page; the window's last tab stays what it is.
    pub fn to_home(&mut self, id: &str) -> bool {
        if !self.find(id).is_some_and(|(w, _)| self.windows[w].tabs.iter().any(|t| t.id != id && !t.home)) {
            return false;
        }
        let Some(tab) = self.tab_mut(id).filter(|t| t.tool.is_some()) else { return false };
        (tab.home, tab.tool) = (true, None);
        true
    }

    /// A new-tab page always closes; any other tab while its window keeps one that is not such a
    /// page, or as the only tab of a window beside the main one.
    pub fn closable(&self, id: &str) -> bool {
        self.find(id).is_some_and(|(w, t)| {
            let tabs = &self.windows[w].tabs;
            tabs.len() > 1 && (tabs[t].home || tabs.iter().any(|o| o.id != id && !o.home)) || w > 0 && tabs.len() == 1
        })
    }

    pub fn select(&mut self, id: &str) -> bool {
        let Some((w, t)) = self.find(id) else { return false };
        let changed = self.windows[w].active != t;
        self.windows[w].active = t;
        changed
    }

    /// Brings the next (`step` 1) or previous (-1) tab to front, wrapping around.
    pub fn cycle(&mut self, window: &str, step: isize) {
        if let Some(w) = self.windows.iter_mut().find(|w| w.id == window) {
            w.active = (w.active as isize + step).rem_euclid(w.tabs.len() as isize) as usize;
        }
    }

    /// Takes a tab out of its window; a window left empty goes, the main window never.
    fn take(&mut self, w: usize, t: usize) -> Tab {
        let win = &mut self.windows[w];
        let tab = win.tabs.0.remove(t);
        if win.active > t || win.active >= win.tabs.len() {
            win.active = win.active.saturating_sub(1);
        }
        if win.tabs.is_empty() {
            self.windows.remove(w);
        }
        tab
    }

    /// Closes a tab and ends its replay. The main window's last tab stays. Returns true when closed.
    pub fn close_tab(&mut self, id: &str) -> bool {
        let Some((w, t)) = self.find(id) else { return false };
        if !self.closable(id) {
            return false;
        }
        let mut tab = self.take(w, t);
        tab.replay = None;
        if !tab.home {
            self.closed.push(tab);
            if self.closed.len() > CLOSED_MAX {
                self.closed.remove(0);
            }
        }
        true
    }

    /// Brings the last closed tab back into `window`.
    pub fn reopen(&mut self, window: &str) -> Option<String> {
        let at = self.windows.iter().position(|w| w.id == window)?;
        let mut tab = self.closed.pop()?;
        if let Some(s) = &self.shared {
            s.apply(&mut tab.workspace);
        }
        let id = tab.id.clone();
        let win = &mut self.windows[at];
        win.tabs.0.push(tab);
        win.active = win.tabs.len() - 1;
        Some(id)
    }

    /// Moves a tab to position `to` in its window.
    pub fn reorder(&mut self, id: &str, to: usize) -> bool {
        let Some((w, t)) = self.find(id) else { return false };
        let win = &mut self.windows[w];
        let to = to.min(win.tabs.len() - 1);
        if to == t {
            return false;
        }
        let front = win.active_tab().id.clone();
        let tab = win.tabs.0.remove(t);
        win.tabs.0.insert(to, tab);
        win.active = win.tabs.iter().position(|x| x.id == front).unwrap_or(0);
        true
    }

    /// An empty name gives the tab its symbol back.
    pub fn rename(&mut self, id: &str, name: &str) -> bool {
        let Some(tab) = self.tab_mut(id) else { return false };
        let name = Some(name.trim().to_string()).filter(|n| !n.is_empty());
        let changed = tab.name != name;
        tab.name = name;
        changed
    }

    /// Moves a tab into a window of its own; returns the new window's id.
    pub fn move_to_window(&mut self, id: &str) -> Option<String> {
        let (w, t) = self.find(id)?;
        let tab = &self.windows[w].tabs[t];
        if self.windows[w].tabs.len() == 1 || tab.home || tab.tool.is_some() || !self.closable(id) {
            return None;
        }
        let tab = self.take(w, t);
        let window = self.new_id("w");
        self.windows.push(Window { id: window.clone(), tabs: Tabs(vec![tab]), active: 0, rest: Map::new() });
        Some(window)
    }

    /// Moves a tab back into the main window.
    pub fn move_to_main(&mut self, id: &str) -> bool {
        match self.find(id) {
            Some((w, t)) if w > 0 => {
                let tab = self.take(w, t);
                let main = &mut self.windows[0];
                main.tabs.0.push(tab);
                main.active = main.tabs.len() - 1;
                true
            }
            _ => false,
        }
    }

    /// Takes the active chart of tab `id` out into a window of its own; returns the window.
    pub fn pop_chart(&mut self, id: &str) -> Option<String> {
        let source = self.tab_mut(id)?;
        let popped = source.workspace.pop_out();
        let mut ws = source.workspace.clone();
        ws.set_layout(LayoutId::One);
        ws.all_charts_mut()[0] = popped.chart.clone();
        let only = popped.chart.id.clone();
        ws.set_active(&only);
        // The new window's tab holds this one chart.
        let ws = Workspace::from_value(&{
            let mut v = ws.to_value();
            v["charts"] = json!([v["charts"][0]]);
            v["activeCellId"] = json!(only);
            v
        });
        let tab_id = self.new_id("t");
        let mut tab = Tab::chart(&tab_id, ws);
        tab.popped = Some((id.to_string(), popped));
        let window = self.new_id("w");
        self.windows.push(Window { id: window.clone(), tabs: Tabs(vec![tab]), active: 0, rest: Map::new() });
        Some(window)
    }

    /// A closed secondary window: a popped chart goes back into its grid, and every other tab,
    /// or a chart whose grid changed meanwhile, moves to the main window. Nothing is lost.
    pub fn close_window(&mut self, window: &str) -> bool {
        let Some(w) = self.windows.iter().position(|x| x.id == window).filter(|&w| w > 0) else { return false };
        let tabs = self.windows.remove(w).tabs.0;
        for mut tab in tabs {
            if let Some((source, mut popped)) = tab.popped.take() {
                let chart = tab.workspace.active().clone();
                let unchanged = chart.symbol == popped.chart.symbol && chart.timeframe == popped.chart.timeframe && chart.rest == popped.chart.rest;
                popped.chart = chart;
                if let Some(t) = self.tab_mut(&source) {
                    if t.workspace.bring_back(&popped) {
                        continue;
                    }
                    // A copy of the grid's only chart: the original is still there.
                    if popped.is_copy() && unchanged {
                        continue;
                    }
                }
            }
            self.windows[0].tabs.0.push(tab);
            self.windows[0].active = self.windows[0].tabs.len() - 1;
        }
        true
    }

    /// Call after tab `id` changed. A change to the shared settings goes to every other tab;
    /// returns the tabs that changed. The first call ever takes that tab's settings.
    pub fn share_settings(&mut self, id: &str) -> Vec<String> {
        let Some(tab) = self.tab(id) else { return Vec::new() };
        let next = SharedSettings::take(&tab.workspace);
        if self.shared.as_ref() == Some(&next) {
            return Vec::new();
        }
        let mut changed = Vec::new();
        for t in self.windows.iter_mut().flat_map(|w| w.tabs.0.iter_mut()) {
            if next.apply(&mut t.workspace) {
                changed.push(t.id.clone());
            }
        }
        self.shared = Some(next);
        changed
    }

    /// Takes over how `from` looks and is used: theme, time zone, chart style, language and
    /// shortcuts. Markets, tabs and drawings stay.
    pub fn take_look(&mut self, from: &App) {
        let look = from.shared.clone().unwrap_or_else(|| SharedSettings::take(&from.windows[0].active_tab().workspace));
        for t in self.windows.iter_mut().flat_map(|w| w.tabs.0.iter_mut()) {
            look.apply(&mut t.workspace);
        }
        self.shared = Some(look);
        for key in ["language", "shortcuts"] {
            match from.rest.get(key) {
                Some(v) => self.rest.insert(key.into(), v.clone()),
                None => self.rest.remove(key),
            };
        }
    }

    /// Puts the shared settings on a tab, e.g. on charts a larger layout brought back.
    pub fn apply_shared(&mut self, id: &str) -> bool {
        let Some(shared) = self.shared.clone() else { return false };
        self.tab_mut(id).is_some_and(|t| shared.apply(&mut t.workspace))
    }

    pub fn load(raw: Option<&str>, tools: &[&str]) -> Loaded {
        Self::load_for(raw, tools, "EURUSD")
    }

    /// Opens on `symbol` when nothing usable is saved.
    pub fn load_for(raw: Option<&str>, tools: &[&str], symbol: &str) -> Loaded {
        let Some(raw) = raw else { return Loaded { app: Self::on(symbol), damaged: false } };
        let v: Value = serde_json::from_str(raw).unwrap_or(Value::Null);
        let mut rest = object(Some(&v));
        let mut damaged = false;
        let mut app = Self { windows: Vec::new(), ..Self::default() };
        let windows = rest.remove("windows");
        for w in windows.as_ref().and_then(Value::as_array).into_iter().flatten() {
            let mut wr = object(Some(w));
            let id = text(wr.remove("id").as_ref());
            let active = text(wr.remove("active").as_ref());
            let mut tabs = Vec::new();
            for t in wr.remove("tabs").as_ref().and_then(Value::as_array).into_iter().flatten() {
                match Tab::from_value(t, tools) {
                    Some(t) if !tabs.iter().any(|o: &Tab| o.id == t.id) && app.find(&t.id).is_none() => tabs.push(t),
                    _ => damaged = true,
                }
            }
            let Some(id) = id.filter(|i| !app.windows.iter().any(|w| &w.id == i)) else {
                damaged = true;
                continue;
            };
            if tabs.is_empty() {
                damaged = true;
                continue;
            }
            let active = tabs.iter().position(|t| Some(&t.id) == active.as_ref()).unwrap_or(0);
            app.windows.push(Window { id, tabs: Tabs(tabs), active, rest: wr });
        }
        if app.windows.is_empty() {
            return Loaded { app: Self::on(symbol), damaged: true };
        }
        rest.remove("version");
        app.rest = rest;
        app.shared = Some(SharedSettings::take(&app.windows[0].active_tab().workspace));
        Loaded { app, damaged }
    }

    /// Reads what the earlier app saved: the tab list under `{key}-tabs` and one document per tab.
    pub fn from_legacy(key: &str, files: &BTreeMap<String, String>, tools: &[&str]) -> Loaded {
        let (active, ids, kinds) = read_tab_list(files.get(&format!("{key}-tabs")).map(String::as_str), tools);
        let mut damaged = false;
        let tabs: Vec<Tab> = ids
            .iter()
            .map(|id| {
                let file = if id == "main" { key.to_string() } else { format!("{key}-tab-{id}") };
                let state: Value = match files.get(&file) {
                    Some(raw) => serde_json::from_str(raw).unwrap_or_else(|_| {
                        damaged = true;
                        Value::Null
                    }),
                    None => Value::Null,
                };
                let mut tab = Tab::chart(id, Workspace::from_value(&state));
                tab.tool = kinds.get(id).cloned();
                tab
            })
            .collect();
        let mut app = Self::default();
        app.windows[0].active = ids.iter().position(|i| *i == active).unwrap_or(0);
        app.windows[0].tabs = Tabs(tabs);
        Loaded { app, damaged }
    }

    pub fn save(&self) -> String {
        let mut windows = Vec::new();
        for w in &self.windows {
            let tabs: Vec<&Tab> = w.tabs.iter().filter(|t| !t.home).collect();
            if tabs.is_empty() {
                continue;
            }
            // On a new-tab page the tab it was opened from counts as the one in front.
            let front = w.active_tab();
            let front = front.rest.get(FROM).filter(|_| front.home).and_then(Value::as_str).unwrap_or(&front.id);
            let active = tabs.iter().find(|t| t.id == front).unwrap_or(&tabs[0]);
            let mut m = w.rest.clone();
            m.insert("id".into(), json!(w.id));
            m.insert("active".into(), json!(active.id));
            m.insert("tabs".into(), Value::Array(tabs.iter().map(|t| t.to_value()).collect()));
            windows.push(Value::Object(m));
        }
        let mut m = self.rest.clone();
        m.insert("version".into(), json!(1));
        m.insert("windows".into(), Value::Array(windows));
        Value::Object(m).to_string()
    }
}
