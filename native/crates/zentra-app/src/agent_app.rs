//! The app's side of the agent bridge: the "Allow agents" switch, the requests `AgentServer`
//! forwards, the calls that wait for another thread, the screenshot and the log.

use std::collections::{BTreeMap, VecDeque};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use iced::advanced::widget::{Id, Operation, operate, operation::Outcome};
use iced::futures::channel::mpsc::unbounded;
use iced::{Rectangle, Task, window};
use serde_json::{Value, json};
use zentra_backend::agent::{AgentServer, call_timeout};
use zentra_core::Ohlcv;

use super::backtest_job::BarsReply;
use super::i18n::msg;
use super::persist::TextFile;
use super::{App, ChartKey, Message, RightPanel};
use crate::feed::{FeedCommand, FeedEvent};

#[path = "agent_tools.rs"]
pub mod tools;
#[path = "agent_work.rs"]
pub mod work;

const ENABLED_KEY: &str = "zentra.agents.enabled";
/// How long the chip stays lit after a call.
const LIT: Duration = Duration::from_secs(10);
const RECENT: usize = 20;
const LOG_LIMIT: usize = 200;
/// `BacktestBars` numbers from here on are an agent's: the request id sits above the low 20 bits.
pub const BARS_NUMBER: u64 = 1 << 62;
/// The indicator name under which `get_bars` asks the terminal.
const FETCH: &str = "agent";
/// The most bars the terminal is asked for at once.
pub const PAGE: usize = 5000;

#[derive(Debug, Clone)]
pub struct Request {
    pub id: u64,
    pub method: String,
    pub params: Value,
    pub session: Option<String>,
}

#[derive(Debug, Clone)]
pub enum AgentMsg {
    /// The Settings switch.
    Allow(bool),
    /// The listener started (its port) or stopped.
    Switched(Result<Option<u16>, String>),
    Request(Box<Request>),
    /// Look for finished work and calls past their time.
    Poll,
    PerfDone(u64),
    Locate(u64),
    Located(u64, Option<Rectangle>),
    Shot(u64, Rectangle, window::Screenshot),
    Popover(bool),
    Copy,
    ResetToken,
    Dim,
}

/// What a finished piece of work brings back.
pub enum Done {
    Answer(Result<Value, String>),
    /// The result as it goes out, content blocks and all.
    Content(Result<Value, String>),
    /// The inputs of a script `add_indicator` was asked to add.
    Schema(Result<Vec<tools::Field>, String>),
}

pub type Inbox = Arc<Mutex<Vec<(u64, Done)>>>;

pub enum Kind {
    Script,
    AddScript(Box<tools::AddScript>),
    Backtest { replies: Option<Sender<BarsReply>> },
    Bars(Box<tools::BarsWait>),
    Perf(Box<tools::PerfWait>),
    Shot { tab: String, cell: String, whole: bool },
}

pub struct Waiting {
    pub deadline: Instant,
    pub kind: Kind,
    pub mutates: bool,
    pub cancel: Arc<AtomicBool>,
}

#[derive(Default)]
pub struct AgentUi {
    /// The switch as the user set it.
    pub enabled: bool,
    /// The port while the listener runs.
    pub port: Option<u16>,
    switching: bool,
    server: Option<Arc<AgentServer>>,
    /// Calls waiting for another thread or the terminal.
    pub waiting: BTreeMap<u64, Waiting>,
    /// Changing calls that wait for the one before them: request and when it came.
    queue: VecDeque<(Request, Instant)>,
    pub inbox: Inbox,
    /// Answers when no listener runs (tests).
    pub outbox: Vec<(u64, Result<Value, String>)>,
    /// The last calls, oldest first: tool and when (epoch ms).
    pub calls: VecDeque<(String, i64)>,
    last_call: Option<Instant>,
    pub popover: bool,
    pub token: String,
    /// Errors and warnings while the bridge is on: when, level, text.
    pub log: VecDeque<(i64, &'static str, String)>,
    last_logged: Option<String>,
    /// Times the interface was built, by window: `perf_sample` reads the growth.
    pub views: Mutex<BTreeMap<String, u64>>,
    /// Script runs on the charts, by name.
    pub script_runs: BTreeMap<String, u64>,
    pub backtests: work::Backtests,
    /// A screenshot is being taken: the toast is not drawn.
    pub capturing: bool,
}

impl AgentUi {
    pub fn lit(&self) -> bool {
        self.last_call.is_some_and(|t| t.elapsed() < LIT)
    }

    /// The token and the command are only read while the popover shows them.
    pub fn command(&self) -> String {
        let port = self.port.unwrap_or(18769);
        format!("claude mcp add --transport http zentra http://127.0.0.1:{port}/mcp --header \"Authorization: Bearer {}\"", self.token)
    }

    fn reply(&mut self, id: u64, out: Result<Value, String>) {
        match &self.server {
            Some(s) => match out {
                Ok(v) => s.reply(id, Some(v), None),
                Err(e) => s.reply(id, None, Some(e)),
            },
            None => self.outbox.push((id, out)),
        }
    }
}

/// A tool's result in MCP's shape.
pub fn text_result(text: String, error: bool) -> Value {
    let mut out = json!({"content": [{"type": "text", "text": text}]});
    if error {
        out["isError"] = true.into();
    }
    out
}

fn wrap(out: Result<Value, String>) -> Value {
    match out {
        Ok(v) => text_result(v.to_string(), false),
        Err(e) => text_result(e, true),
    }
}

/// Finds the bounds of one container.
struct Find(Id, Option<Rectangle>);

impl Operation<Option<Rectangle>> for Find {
    fn traverse(&mut self, inner: &mut dyn FnMut(&mut dyn Operation<Option<Rectangle>>)) {
        inner(self);
    }
    fn container(&mut self, id: Option<&Id>, bounds: Rectangle) {
        if id == Some(&self.0) {
            self.1 = Some(bounds);
        }
    }
    fn finish(&self) -> Outcome<Option<Rectangle>> {
        Outcome::Some(self.1)
    }
}

pub fn cell_id(key: &ChartKey) -> Id {
    Id::from(format!("agent-cell:{}:{}", key.0, key.1))
}

pub fn grid_id(tab: &str) -> Id {
    Id::from(format!("agent-grid:{tab}"))
}

/// The part of a window picture inside `at` (logical pixels).
pub fn crop(shot: &window::Screenshot, at: Rectangle) -> Option<window::Screenshot> {
    let f = shot.scale_factor;
    let x = (at.x * f).round().max(0.0) as u32;
    let y = (at.y * f).round().max(0.0) as u32;
    let width = ((at.width * f).round() as u32).min(shot.size.width.saturating_sub(x));
    let height = ((at.height * f).round() as u32).min(shot.size.height.saturating_sub(y));
    shot.crop(Rectangle { x, y, width, height }).ok()
}

impl App {
    /// Reads the saved switch and starts the listener when it is on.
    pub(super) fn agent_start(&mut self) -> Task<Message> {
        // Demo and picture runs have no saved switch.
        if self.data_dir.is_none() {
            return Task::none();
        }
        let saved = TextFile::new(self.data_dir.clone(), ENABLED_KEY).read().ok().flatten();
        self.agent.enabled = saved.is_some_and(|s| s.trim() == "true");
        self.agent_sync()
    }

    fn agent_save_switch(&mut self) {
        let mut file = TextFile::new(self.data_dir.clone(), ENABLED_KEY);
        // Read first: the file type keeps damaged files safe that way.
        let _ = file.read();
        if let Err(e) = file.write(if self.agent.enabled { "true" } else { "false" }) {
            self.last_error = Some(format!("{}: {e}", msg("toolbar.agents", "Agents")));
        }
    }

    /// Brings the listener to the switch, one change at a time. Demo and screenshot runs never
    /// open a port.
    fn agent_sync(&mut self) -> Task<Message> {
        let ui = &mut self.agent;
        if ui.switching || ui.enabled == ui.port.is_some() {
            return Task::none();
        }
        let (on, Some(dir)) = (ui.enabled, self.data_dir.clone().filter(|_| !self.offline)) else { return Task::none() };
        let mut tasks = Vec::new();
        let server = ui.server.get_or_insert_with(|| {
            let (tx, rx) = unbounded();
            tasks.push(Task::run(rx, |r| Message::Agent(AgentMsg::Request(Box::new(r)))));
            Arc::new(AgentServer::new(
                dir,
                Box::new(move |id, method, params, session| {
                    let request = Request { id, method: method.into(), params, session: session.map(str::to_owned) };
                    tx.unbounded_send(request).map_err(|_| "Zentra is closing".to_string())
                }),
            ))
        });
        ui.switching = true;
        let server = server.clone();
        tasks.push(Task::perform(async move { server.enable(on).await.map(|port| on.then_some(port)) }, |r| Message::Agent(AgentMsg::Switched(r))));
        Task::batch(tasks)
    }

    fn agent_off(&mut self) {
        let ui = &mut self.agent;
        ui.popover = false;
        ui.token.clear();
        ui.capturing = false;
        let off = || Ok(text_result("agent bridge turned off".into(), true));
        let gone: Vec<u64> = ui.waiting.keys().copied().collect();
        for (_, w) in std::mem::take(&mut ui.waiting) {
            w.cancel.store(true, Ordering::Relaxed);
        }
        let queued: Vec<u64> = std::mem::take(&mut ui.queue).into_iter().map(|q| q.0.id).collect();
        for id in gone.into_iter().chain(queued) {
            ui.reply(id, off());
        }
    }

    pub(super) fn update_agent(&mut self, m: AgentMsg) -> Task<Message> {
        match m {
            AgentMsg::Allow(on) => {
                self.agent.enabled = on;
                self.agent_save_switch();
                if !on {
                    self.agent_off();
                }
                return self.agent_sync();
            }
            AgentMsg::Switched(result) => {
                self.agent.switching = false;
                match result {
                    Ok(port) => self.agent.port = port,
                    Err(e) => {
                        self.agent.enabled = self.agent.port.is_some();
                        self.agent_save_switch();
                        self.last_error = Some(format!("{}: {e}", msg("toolbar.agents", "Agents")));
                        return Task::none();
                    }
                }
                return self.agent_sync();
            }
            AgentMsg::Request(request) => return self.agent_request(*request),
            AgentMsg::Poll => return self.agent_poll(),
            AgentMsg::PerfDone(id) => {
                if let Some(w) = self.agent.waiting.remove(&id)
                    && let Kind::Perf(wait) = w.kind
                {
                    let report = self.perf_report(&wait);
                    self.agent.reply(id, Ok(wrap(Ok(report))));
                }
            }
            AgentMsg::Locate(id) => {
                let Some(Kind::Shot { tab, cell, whole }) = self.agent.waiting.get(&id).map(|w| &w.kind) else { return Task::none() };
                let target = if *whole { grid_id(tab) } else { cell_id(&(tab.clone(), cell.clone())) };
                return operate(Find(target, None)).map(move |at| Message::Agent(AgentMsg::Located(id, at)));
            }
            AgentMsg::Located(id, at) => {
                let Some(Kind::Shot { tab, .. }) = self.agent.waiting.get(&id).map(|w| &w.kind) else { return Task::none() };
                let window = self.shot_window(tab);
                match (at, window) {
                    (Some(at), Ok(window)) => return window::screenshot(window).map(move |s| Message::Agent(AgentMsg::Shot(id, at, s))),
                    (_, Err(e)) => self.agent_finish(id, Done::Content(Err(e))),
                    (None, _) => self.agent_finish(id, Done::Content(Err("nothing to capture".into()))),
                }
            }
            AgentMsg::Shot(id, at, shot) => {
                let Some(w) = self.agent.waiting.get(&id) else { return Task::none() };
                let Kind::Shot { tab, cell, .. } = &w.kind else { return Task::none() };
                let (tab, cell) = (tab.clone(), cell.clone());
                self.agent.capturing = false;
                // Something may have opened over the chart since the picture was asked for.
                match self.shot_window(&tab).ok().and_then(|_| crop(&shot, at)) {
                    Some(part) => work::encode_shot(&self.agent.inbox, id, json!({"tab": tab, "cell": cell}), part),
                    None => self.agent_finish(id, Done::Content(Err("nothing to capture".into()))),
                }
            }
            AgentMsg::Popover(open) => {
                self.agent.popover = open;
                if open {
                    self.agent.token = self.agent.server.as_ref().and_then(|s| s.token().ok()).unwrap_or_default();
                } else {
                    self.agent.token.clear();
                }
            }
            AgentMsg::Copy => return iced::clipboard::write(self.agent.command()),
            AgentMsg::ResetToken => {
                if let Some(server) = &self.agent.server {
                    match server.reset_token() {
                        Ok(token) => self.agent.token = token,
                        Err(e) => self.last_error = Some(format!("{}: {e}", msg("toolbar.agents", "Agents"))),
                    }
                }
            }
            AgentMsg::Dim => {}
        }
        self.agent_next()
    }

    /// One MCP request. The server has checked the token, the host and the origin.
    pub fn agent_request(&mut self, request: Request) -> Task<Message> {
        match request.method.as_str() {
            _ if !self.agent.enabled => self.agent.reply(request.id, Err("agent bridge turned off".into())),
            "tools/list" => self.agent.reply(request.id, Ok(tools::list())),
            "tools/call" => {
                let name = request.params["name"].as_str().unwrap_or_default().to_string();
                let Some(tool) = tools::find(&name) else {
                    self.agent.reply(request.id, Err(format!("unknown tool: {}", name.chars().take(80).collect::<String>())));
                    return Task::none();
                };
                self.agent.calls.push_back((name, self.trading.now()));
                if self.agent.calls.len() > RECENT {
                    self.agent.calls.pop_front();
                }
                self.agent.last_call = Some(Instant::now());
                let dim = Task::perform(tokio_sleep(LIT + Duration::from_millis(50)), |()| Message::Agent(AgentMsg::Dim));
                if tool.mutates && (self.agent_changing() || !self.agent.queue.is_empty()) {
                    self.agent.queue.push_back((request, Instant::now()));
                    return dim;
                }
                return Task::batch([dim, self.agent_run(request, Instant::now())]);
            }
            other => {
                let e = format!("unknown method: {}", other.chars().take(80).collect::<String>());
                self.agent.reply(request.id, Err(e));
            }
        }
        Task::none()
    }

    fn agent_changing(&self) -> bool {
        self.agent.waiting.values().any(|w| w.mutates)
    }

    fn agent_run(&mut self, request: Request, arrived: Instant) -> Task<Message> {
        let id = request.id;
        let Some(tool) = request.params["name"].as_str().and_then(tools::find) else { return Task::none() };
        let empty = json!({});
        let args = match &request.params["arguments"] {
            Value::Null => &empty,
            v => v,
        };
        // A queued call whose caller has given up is not run.
        let deadline = arrived + call_timeout("tools/call", &request.params);
        let out = match tools::validate(&tool.schema, args) {
            _ if Instant::now() >= deadline => Err("Zentra did not answer in time".to_string()),
            Some(problem) => Err(problem),
            None => self.agent_tool(id, tool.name, args, request.session.as_deref()),
        };
        match out {
            Ok(tools::Out::Ready(v)) => self.agent.reply(id, Ok(wrap(Ok(v)))),
            Ok(tools::Out::Wait(kind, task, cancel)) => {
                self.agent.waiting.insert(id, Waiting { deadline, kind, mutates: tool.mutates, cancel });
                return task;
            }
            Err(e) => self.agent.reply(id, Ok(text_result(e, true))),
        }
        Task::none()
    }

    /// Starts the queued changing calls while none is under way.
    fn agent_next(&mut self) -> Task<Message> {
        let mut tasks = Vec::new();
        while !self.agent_changing() {
            let Some((request, arrived)) = self.agent.queue.pop_front() else { break };
            tasks.push(self.agent_run(request, arrived));
        }
        Task::batch(tasks)
    }

    fn agent_finish(&mut self, id: u64, done: Done) {
        let Some(w) = self.agent.waiting.remove(&id) else { return };
        let out = match (w.kind, done) {
            (Kind::AddScript(add), Done::Schema(schema)) => wrap(schema.and_then(|s| self.add_script(*add, s))),
            (kind, done) => {
                if matches!(kind, Kind::Shot { .. }) {
                    self.agent.capturing = false;
                }
                match done {
                    Done::Answer(out) => wrap(out),
                    Done::Content(Ok(v)) => v,
                    Done::Content(Err(e)) => text_result(e, true),
                    Done::Schema(_) => text_result("unexpected result".into(), true),
                }
            }
        };
        self.agent.reply(id, Ok(out));
    }

    fn agent_poll(&mut self) -> Task<Message> {
        let done = self.agent.inbox.lock().map(|mut d| std::mem::take(&mut *d)).unwrap_or_default();
        for (id, done) in done {
            self.agent_finish(id, done);
        }
        let now = Instant::now();
        let late: Vec<u64> = self.agent.waiting.iter().filter(|(_, w)| now >= w.deadline && !matches!(w.kind, Kind::Perf(_))).map(|(id, _)| *id).collect();
        for id in late {
            if let Some(w) = self.agent.waiting.get(&id) {
                w.cancel.store(true, Ordering::Relaxed);
            }
            self.agent_finish(id, Done::Content(Err("Zentra did not answer in time".into())));
        }
        self.agent_next()
    }

    /// True while something is waited for that only a tick can notice.
    pub(super) fn agent_ticking(&self) -> bool {
        self.agent.waiting.values().any(|w| !matches!(w.kind, Kind::Perf(_)))
    }

    /// The window a chart picture may be taken of: the tab is on screen and nothing covers it.
    pub fn shot_window(&self, tab: &str) -> Result<window::Id, String> {
        let win = self.doc.windows.iter().find(|w| w.active_tab().id == tab).ok_or("the tab is not in front: call set_active_tab first")?;
        let id = *self.windows.get(&win.id).ok_or("the window is not open")?;
        if self.minimized.contains(&id) {
            return Err("the window is minimized".into());
        }
        let focused = win.id == self.focus;
        let covered = win.active_tab().home
            || self.wheel_window == Some(id)
            || self.agent.popover
            || self.strategies.overlay.is_some()
            || (focused
                && (self.dialog.is_some()
                    || self.menu.is_some()
                    || self.journal_covers()
                    || self.strategies_cover()
                    || (self.right_panel == RightPanel::Backtest && (self.backtest.full || self.backtest.setup.is_some() || self.backtest.save_preset.is_some()))
                    || (self.right_panel == RightPanel::Script && (self.script_ui.cover || self.script_ui.question.is_some()))
                    || (self.right_panel == RightPanel::Trade && self.trading.size_menu)));
        if covered { Err("something the user opened covers the chart".into()) } else { Ok(id) }
    }

    /// Bars for `get_bars` or an agent's backtest; `None` passes on every other event.
    pub(super) fn agent_mt5(&mut self, event: FeedEvent) -> Option<FeedEvent> {
        match event {
            FeedEvent::Fetched { instance, id, mut bars, .. } if instance == FETCH => {
                self.agent_bars(id, bars.pop().unwrap_or_default().into_iter().map(super::to_bar).collect());
                None
            }
            FeedEvent::BacktestBars { number, reply } if number >= BARS_NUMBER => {
                if let Some(Waiting { kind: Kind::Backtest { replies: Some(tx) }, .. }) = self.agent.waiting.get(&((number - BARS_NUMBER) >> 20)) {
                    let reply = reply.map(|(bars, spec)| super::backtest_job::TerminalBars { bars: bars.into_iter().map(super::to_bar).collect(), spec });
                    let _ = tx.send((number, reply));
                }
                None
            }
            other => Some(other),
        }
    }

    /// One page of `get_bars` came: ask for the next older one, or answer.
    pub(super) fn agent_bars(&mut self, id: u64, page: Vec<Ohlcv>) {
        let Some(Waiting { kind: Kind::Bars(wait), .. }) = self.agent.waiting.get_mut(&id) else { return };
        if let Some(next) = wait.take(page) {
            let command = FeedCommand::Fetch { key: (String::new(), String::new()), instance: FETCH.into(), id, requests: vec![next] };
            self.send(command);
            return;
        }
        let out = wait.answer();
        self.agent_finish(id, Done::Answer(out));
    }

    /// Keeps the app's errors for `get_logs`, without the secrets the app holds.
    pub(super) fn agent_log(&mut self) {
        if !self.agent.enabled || self.agent.last_logged == self.last_error {
            return;
        }
        self.agent.last_logged.clone_from(&self.last_error);
        if let Some(text) = &self.last_error {
            let mut text = text.clone();
            for secret in [&self.trading.display.telegram_token, &self.agent.token] {
                if !secret.is_empty() {
                    text = text.replace(secret.as_str(), "***");
                }
            }
            self.agent.log.push_back((self.trading.now(), "error", text.chars().take(2000).collect()));
            if self.agent.log.len() > LOG_LIMIT {
                self.agent.log.pop_front();
            }
        }
    }
}

async fn tokio_sleep(for_: Duration) {
    tokio::time::sleep(for_).await;
}
