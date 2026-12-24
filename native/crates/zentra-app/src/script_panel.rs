//! The Script panel's state: the saved scripts, the one in the editor, and what its buttons do.

use std::time::Duration;

use iced::widget::scrollable::AbsoluteOffset;
use iced::Task;

use super::script_editor::{Editor, EditorMsg, LINE, SCROLL_ID};
use super::script_store::{SavedScript, is_strategy};
use super::i18n::msg;
use super::{App, Message, RightPanel};

pub const HEADER: f32 = 45.0;

pub const INDICATOR_TEMPLATE: &str = "// Indicator scripts are JavaScript. See the \"Indicator scripts\" guide.
indicator('My EMA', { overlay: true });

const length = input('length', 20, { title: 'Length', min: 1 });

plot(ta.ema(close, length), 'EMA', { color: '#f0b90b', width: 2 });
";

pub const STRATEGY_TEMPLATE: &str = "// Strategies end with target(). See the \"Algo trading\" guide.
strategy('MA cross', { overlay: true, volume: 0.1 });

const fast = ta.ema(close, input('fast', 9, { min: 1 }));
const slow = ta.ema(close, input('slow', 21, { min: 1 }));
const up = ta.crossover(fast, slow);
const down = ta.crossunder(fast, slow);

// 1 = long, -1 = short, null = keep what you have.
target(close.map((_, i) => (up[i] ? 1 : down[i] ? -1 : null)));

plot(fast, 'Fast', { color: '#f0b90b' });
plot(slow, 'Slow', { color: '#2962ff' });
";

#[derive(Debug, Clone, PartialEq)]
pub enum Question {
    /// The script's id and the name typed.
    Rename(String, String),
    Delete(String),
}

#[derive(Debug, Clone, PartialEq)]
pub enum ScriptMsg {
    /// A run finished.
    Ready,
    Editor(EditorMsg),
    Scrolled(f32, f32),
    WriteDrafts,
    Menu(bool),
    Hover(Option<String>),
    Pick(String),
    New { strategy: bool },
    Favorite(String, bool),
    AskRename,
    AskDelete(String),
    Name(String),
    Confirm,
    Deny,
    Save,
    Run,
    Backtest,
    Cover,
    /// From the Indicators dialog.
    Add(String),
    Open(Option<String>),
}

#[derive(Default)]
pub struct ScriptUi {
    /// The script in the editor.
    pub current: Option<String>,
    pub editor: Editor,
    /// Its saved text as the editor last saw it, to follow changes made elsewhere.
    saved: String,
    pub menu: bool,
    pub hovered: Option<String>,
    pub question: Option<Question>,
    /// Text and whether it is an error; none shows the keys.
    pub status: Option<(String, bool)>,
    pub error_line: Option<usize>,
    /// The chart and indicator whose first run the status waits for, and whether it was there before.
    pub waiting: Option<(super::ChartKey, String, bool)>,
    pub cover: bool,
    /// Scrolled to, and the height seen.
    scroll: (f32, Option<f32>),
    drafts_waiting: bool,
}

fn now_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}

/// The strategy of the reference pictures.
const PICTURED: &str = "// Moving average cross with a stop and a target.
strategy('EMA cross', { overlay: true, volume: 0.1 });

const fast = input('fast', 10, { title: 'Fast EMA', min: 2, max: 50 });
const slow = input('slow', 30, { title: 'Slow EMA', min: 5, max: 200 });
const stopPct = input('stopPct', 0.3, { title: 'Stop (% of price)', min: 0.05, max: 5, step: 0.05, group: 'Risk' });
const rr = input('rr', 2, { title: 'Target (multiple of the stop)', min: 0.5, max: 10, step: 0.5, group: 'Risk' });

const a = ta.ema(close, fast);
const b = ta.ema(close, slow);
const n = close.length;
const signal = new Array(n).fill(null);
const sl = new Array(n).fill(null);
const tp = new Array(n).fill(null);
for (let i = 1; i < n; i++) {
    const up = a[i] > b[i] && a[i - 1] <= b[i - 1];
    const down = a[i] < b[i] && a[i - 1] >= b[i - 1];
    if (!up && !down) continue;
    const dir = up ? 1 : -1;
    const risk = close[i] * stopPct / 100;
    signal[i] = dir;
    sl[i] = close[i] - dir * risk;
    tp[i] = close[i] + dir * risk * rr;
}

plot(a, 'Fast', { color: '#6fa693' });
plot(b, 'Slow', { color: '#b8645f' });
target(signal, { sl, tp });
";

impl App {
    /// The Script panel's reference pictures; their scripts live in memory only.
    pub(super) fn script_screen(&mut self, name: &str) {
        for (title, source) in [("My EMA", INDICATOR_TEMPLATE), ("EMA cross", PICTURED), ("EMA cross slow", PICTURED)] {
            let mut script = SavedScript::new(title, source);
            script.favorite = title == "My EMA";
            self.scripts.save(script, 0);
        }
        self.right_panel = RightPanel::Script;
        let wanted = if matches!(name, "61-script-strategy" | "61-script-full") { "EMA cross" } else { "My EMA" };
        if let Some(id) = self.scripts.list().iter().find(|s| s.name == wanted).map(|s| s.id.clone()) {
            self.show_script(&id);
        }
        self.script_ui.menu = name == "61-script-menu";
        self.script_ui.cover = name == "61-script-full";
    }

    /// Selects the script in the Backtest panel and opens it.
    pub fn open_backtest(&mut self, script_id: &str) {
        self.backtest_request = Some(script_id.to_string());
        self.right_panel = RightPanel::Backtest;
    }

    /// Hands a strategy to the Strategies canvas and opens it.
    pub fn add_to_strategies(&mut self, script_id: &str) {
        self.strategy_requests.push(script_id.to_string());
        self.right_panel = RightPanel::Strategies;
    }

    pub fn script_dirty(&self) -> bool {
        let ui = &self.script_ui;
        ui.current.is_some() && ui.editor.text() != ui.saved
    }

    fn show_script(&mut self, id: &str) {
        let Some(s) = self.scripts.get(id) else { return };
        let saved = s.source.replace("\r\n", "\n");
        let code = self.scripts.draft(id).map_or_else(|| saved.clone(), str::to_string);
        let ui = &mut self.script_ui;
        (ui.current, ui.saved, ui.editor) = (Some(id.to_string()), saved, Editor::new(&code));
        (ui.status, ui.error_line, ui.waiting, ui.menu, ui.scroll.0) = (None, None, None, false, 0.0);
    }

    fn create_script(&mut self, name: &str, source: &str) {
        let script = SavedScript::new(name, source);
        let id = script.id.clone();
        self.scripts.save(script, now_ms());
        self.show_script(&id);
    }

    /// The open panel always has a script, and follows changes made elsewhere.
    pub(super) fn follow_scripts(&mut self) {
        if self.right_panel != RightPanel::Script {
            return;
        }
        let current = self.script_ui.current.as_deref().and_then(|id| self.scripts.get(id));
        match current {
            Some(s) => {
                let saved = s.source.replace("\r\n", "\n");
                if saved != self.script_ui.saved {
                    if self.script_dirty() {
                        self.script_ui.saved = saved;
                    } else {
                        let id = s.id.clone();
                        self.show_script(&id);
                    }
                }
            }
            None => match self.scripts.list().first().map(|s| s.id.clone()) {
                Some(id) => self.show_script(&id),
                // A first visit starts on the example indicator, saved so it is listed.
                None => self.create_script("My EMA", INDICATOR_TEMPLATE),
            },
        }
    }

    fn save_script(&mut self) {
        if !self.script_dirty() {
            return;
        }
        let Some(s) = self.script_ui.current.as_deref().and_then(|id| self.scripts.get(id)) else { return };
        let text = self.script_ui.editor.text();
        let mut script = s.clone();
        (script.source, script.by_agent, script.owner) = (text.clone(), false, None);
        self.scripts.save(script, now_ms());
        self.script_ui.saved = text;
        let error = self.scripts.error.clone();
        self.script_ui.status = Some(error.map_or_else(|| (msg("script.saved", "Saved.").into(), false), |e| (e, true)));
    }

    /// What runs is what is saved: the button saves first.
    fn run_current(&mut self) {
        self.save_script();
        let Some(id) = self.script_ui.current.clone() else { return };
        self.script_ui.error_line = None;
        if self.scripts.get(&id).is_some_and(|s| is_strategy(&s.source)) {
            self.add_to_strategies(&id);
            self.script_ui.status = Some((msg("script.on_canvas", "On the Strategies canvas: link it to a chart there.").into(), false));
        } else if let Some((instance, updated)) = self.script_to_chart(&id) {
            self.script_ui.waiting = Some((self.active.clone(), instance, updated));
            self.script_ui.status = Some((msg("script.running", "Running…").into(), false));
        }
    }

    pub(super) fn update_script(&mut self, m: ScriptMsg) -> Task<Message> {
        use ScriptMsg as M;
        match m {
            M::Ready => self.script_results(),
            M::Editor(edit) => {
                if let EditorMsg::Action(iced::widget::text_editor::Action::Scroll { lines }) = &edit {
                    // The editor takes the wheel but does not scroll: its page does.
                    return iced::widget::operation::scroll_by(SCROLL_ID, AbsoluteOffset { x: 0.0, y: *lines as f32 * LINE });
                }
                let before = self.script_ui.editor.line();
                let changed = self.script_ui.editor.update(edit);
                let reveal = if self.script_ui.editor.line() != before || changed { self.reveal_cursor() } else { Task::none() };
                if !changed {
                    return reveal;
                }
                self.script_ui.error_line = None;
                let Some(id) = self.script_ui.current.clone() else { return reveal };
                let text = self.script_ui.editor.text();
                self.scripts.set_draft(&id, (text != self.script_ui.saved).then_some(text.as_str()));
                if !std::mem::replace(&mut self.script_ui.drafts_waiting, true) {
                    let later = Task::perform(async { tokio::time::sleep(Duration::from_secs(1)).await }, |()| Message::Script(M::WriteDrafts));
                    return Task::batch([reveal, later]);
                }
                return reveal;
            }
            M::Scrolled(at, height) => self.script_ui.scroll = (at, Some(height)),
            M::WriteDrafts => {
                self.script_ui.drafts_waiting = false;
                self.scripts.write_drafts();
            }
            M::Menu(open) => {
                self.script_ui.menu = open;
                self.script_ui.hovered = None;
            }
            M::Hover(id) => self.script_ui.hovered = id,
            M::Pick(id) => self.show_script(&id),
            M::New { strategy } => {
                let (name, source) = if strategy {
                    (msg("script.untitled_strategy", "Untitled strategy"), STRATEGY_TEMPLATE)
                } else {
                    (msg("script.untitled", "Untitled script"), INDICATOR_TEMPLATE)
                };
                self.create_script(name, source);
                return self.update_script(M::AskRename);
            }
            M::Favorite(id, on) => self.scripts.set_favorite(&id, on),
            M::AskRename => {
                self.script_ui.menu = false;
                let Some(s) = self.script_ui.current.as_deref().and_then(|id| self.scripts.get(id)) else { return Task::none() };
                self.script_ui.question = Some(Question::Rename(s.id.clone(), s.name.clone()));
                return iced::widget::operation::focus("script-name");
            }
            M::AskDelete(id) => {
                self.script_ui.menu = false;
                self.script_ui.question = Some(Question::Delete(id));
            }
            M::Name(name) => {
                if let Some(Question::Rename(_, typed)) = &mut self.script_ui.question {
                    *typed = name;
                }
            }
            M::Confirm => match self.script_ui.question.take() {
                Some(Question::Rename(id, name)) if !name.trim().is_empty() => self.scripts.rename(&id, name.trim()),
                Some(Question::Delete(id)) => self.scripts.remove(&id),
                other => self.script_ui.question = other,
            },
            M::Deny => self.script_ui.question = None,
            M::Save => self.save_script(),
            M::Run => self.run_current(),
            M::Backtest => {
                self.save_script();
                if let Some(id) = self.script_ui.current.clone() {
                    self.open_backtest(&id);
                }
            }
            M::Cover => self.script_ui.cover = !self.script_ui.cover,
            M::Add(id) => {
                self.right_panel = RightPanel::None;
                if self.scripts.get(&id).is_some_and(|s| is_strategy(&s.source)) {
                    self.add_to_strategies(&id);
                } else {
                    self.script_to_chart(&id);
                }
            }
            M::Open(id) => {
                self.right_panel = RightPanel::Script;
                match id {
                    Some(id) => self.show_script(&id),
                    None => self.create_script(msg("script.untitled", "Untitled script"), INDICATOR_TEMPLATE),
                }
            }
        }
        Task::none()
    }

    /// Keeps the cursor's line on screen.
    fn reveal_cursor(&mut self) -> Task<Message> {
        let height = self.script_ui.scroll.1.unwrap_or_else(|| self.window_size(&self.focus).height - 37.0 - HEADER - 31.0);
        let top = self.script_ui.editor.line() as f32 * LINE;
        let at = self.script_ui.scroll.0;
        let to = if top < at {
            top
        } else if top + LINE + 8.0 > at + height {
            top + LINE + 8.0 - height
        } else {
            return Task::none();
        };
        self.script_ui.scroll.0 = to;
        iced::widget::operation::scroll_to(SCROLL_ID, AbsoluteOffset { x: None, y: Some(to) })
    }
}

impl App {
    /// The script's indicator is on the active chart.
    pub fn scripts_on_chart(&self, script_id: &str) -> bool {
        self.script_studies.iter().any(|s| s.id.strip_prefix("script:") == Some(script_id))
    }
}
