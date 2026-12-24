//! Drawing messages and the state of the drawing panels.

#[path = "drawing_demo.rs"]
mod demo;
#[path = "drawing_edit.rs"]
mod edit;
#[path = "drawing_rows.rs"]
pub mod rows;
pub use edit::{set_style, set_tool_style};
#[allow(unused_imports)]
pub use edit::with_field;
use super::typing::{Picker, TypingMsg};
use std::collections::HashMap;
use std::time::Duration;

use iced::keyboard::{self, key::Named};
use iced::widget::text_editor;
use iced::{Event, Task, event, window};
use zentra_chart::drawing_chart;
use zentra_chart::layout::ChartGeometry;
use zentra_drawings::controller::EditRequest;
use zentra_drawings::tools::magnifier_timeframe;
use zentra_drawings::{Anchor, Drawing, DrawingStyle, Group, Input, Key, Magnet, Mods, Pt, tool};
use zentra_trading::paper::Side;
use zentra_workspace::shortcuts::chord_of;
use zentra_chart::ChartInteraction;
use zentra_core::PriceScaleMode;
use super::dialogs::DialogMsg;
use super::prefs::PrefMsg;

use std::collections::BTreeMap;

use super::cell::{Cell, ChartKey, DataSource, Undo, apply_step, diff};
use super::undo;
use crate::mt5_sub::Mt5Command;
use super::i18n::msg;
use super::replay_app::{ReplayCommand, ReplayMsg};
use super::trade_app::TradeMsg;
use super::wheel_app::WheelMsg;
use super::{App, Message, RightPanel};

/// The left toolbar button a tool is listed under: one button holds several menu groups.
pub fn rail_key(t: &zentra_drawings::Tool) -> Group {
    match t.group {
        Group::Channels | Group::Pitchforks => Group::Lines,
        Group::PriceAction | Group::Gann | Group::Geometry => Group::Fibonacci,
        Group::Elliott | Group::Harmonics => Group::Patterns,
        Group::Volume => Group::Trading,
        Group::Brushes | Group::Arrows => Group::Shapes,
        group => group,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Popover {
    Color,
    Fill,
    Width,
    Line,
    /// The tool's own setting: depth, timeframe or shape.
    Choice,
    More,
    /// The magnifier's rising and falling candles.
    FillUp,
    FillDown,
    TextColor,
    TextSize,
    Size,
    Mach,
    Count,
    Templates,
    /// A popover of the settings dialog, by the key it edits.
    Dialog(&'static str),
}

/// What a pointer drag is moving.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Grab {
    /// The toolbar, from where it showed, inside an area where it may be at most here.
    Bar { at: (f32, f32), most: (f32, f32) },
    /// How far the settings dialog is from where it opened.
    Dialog { at: (f32, f32) },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Inputs,
    Style,
    Text,
    Coordinates,
    Visibility,
}

pub struct SettingsBox {
    /// None shows the first of the tool.
    pub tab: Option<Tab>,
    /// How far it was dragged from where it opened.
    pub moved: (f32, f32),
    /// The drawing as the dialog found it.
    pub text: text_editor::Content,
    /// What is typed in number fields, valid or not.
    pub typed: HashMap<&'static str, String>,
}

/// "Save drawing template as…".
pub struct TemplateName {
    pub id: String,
    pub name: String,
    /// Waiting for the answer to "replace it?".
    pub replace: bool,
}

#[derive(Debug, Clone)]
pub enum DrawingMsg {
    Tool(&'static str),
    Star(&'static str),
    OpenGroup(Group),
    /// The ruler or the eraser; again, back to the pointer.
    Mode(zentra_drawings::Mode),
    /// Turns the magnet off, or back on at its last strength.
    ToggleMagnet,
    SetMagnet(Magnet),
    /// Shows or hides the magnet's list.
    OpenMagnet,
    ToggleKeep,
    LockAll,
    HideAll,
    RemoveAll,
    Undo,
    Redo,
    Key(Key),
    Select(String),
    ToggleHidden(String),
    ToggleLocked(String),
    Remove(String),
    Duplicate,
    Popover(Popover),
    Width(f64),
    Choice(&'static str),
    LineStyle(&'static str),
    /// Shows or hides the field for the words under the toolbar.
    EditText,
    PanelText(text_editor::Action),
    PanelDone,
    TextAction(text_editor::Action),
    TextSave,
    TextCancel,
    ResetDefault,
    Front,
    Back,
    TextSize(f64),
    Bold,
    Italic,
    MarkerSize(f64),
    Mach(f64),
    /// One style field of the selection, by its saved name.
    Set(&'static str, serde_json::Value),
    Grip(Grab),
    OpenSettings,
    SettingsTab(Tab),
    SettingsOk,
    SettingsCancel,
    Typed(&'static str, String),
    DialogText(text_editor::Action),
    Preview(Option<Box<DrawingStyle>>),
    ApplyStyle(Box<DrawingStyle>),
    ApplyDefault,
    TemplateAsk,
    TemplateNamed(String),
    TemplateSubmit,
    TemplateAnswer(bool),
    TemplateDelete(String),
    TemplateCancel,
    CreateAlert,
    LimitOrder,
    /// How many circles a sonic tool draws.
    Count(u32),
    Save(u64),
}

/// The `instance` of a fetch for the magnifier, followed by its timeframe.
pub const MAGNIFIER: &str = "magnifier:";
pub const EDITOR_ID: &str = "drawing-text";
pub const PANEL_ID: &str = "drawing-panel";

#[derive(Default)]
pub struct DrawingUi {
    pub open_group: Option<Group>,
    pub open_magnet: bool,
    /// The magnet was last on at its strong setting.
    strong_magnet: bool,
    pub popover: Option<Popover>,
    pub editor: Option<(EditRequest, text_editor::Content)>,
    /// The words the editor opened with.
    before_edit: String,
    /// The field under the toolbar, and the drawing it is for.
    pub text_panel: Option<(String, text_editor::Content)>,
    pub settings: Option<SettingsBox>,
    pub template_name: Option<TemplateName>,
    pub grab: Option<(Grab, Option<iced::Point>)>,
    /// The style under a previewed template.
    preview: Option<(String, DrawingStyle)>,
    /// Typed in a picker opened from the toolbar.
    typed: HashMap<&'static str, String>,
    /// The dialog's last tab per tool, while the app runs.
    pub tabs: HashMap<String, Tab>,
    /// Tool shown on each group button.
    pub last_tool: HashMap<u8, &'static str>,
    save_generation: u64,
    save_waiting: bool,
    /// What Ctrl+C took.
    copied: Vec<Drawing>,
    /// The text field that has just opened and needs the keyboard.
    focus_editor: Option<&'static str>,
    scheduled: Option<(u64, zentra_drawings::Settings)>,
}

/// Keys that act on the app; widgets with focus keep theirs.
pub fn key_event(event: Event, status: event::Status, window: window::Id) -> Option<Message> {
    // Held Ctrl, Alt and Shift, which a mouse press does not carry.
    static HELD: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    match &event {
        Event::Keyboard(keyboard::Event::ModifiersChanged(now)) => HELD.store(now.bits(), std::sync::atomic::Ordering::Relaxed),
        // The side buttons do nothing of their own, so they are keys like any other, also over a dialog.
        Event::Mouse(iced::mouse::Event::ButtonPressed(button)) => {
            let name = match button {
                iced::mouse::Button::Back => "mouse4",
                iced::mouse::Button::Forward => "mouse5",
                _ => return None,
            };
            let held = keyboard::Modifiers::from_bits_truncate(HELD.load(std::sync::atomic::Ordering::Relaxed));
            return Some(Message::KeyPress { window, chord: chord_of(name, held.control(), held.alt(), held.shift()), key: None });
        }
        _ => {}
    }
    let Event::Keyboard(keyboard::Event::KeyPressed { key, modified_key, modifiers, text, .. }) = event else {
        return None;
    };
    if status == event::Status::Captured {
        // A field takes Escape to let the keyboard go; the dialog it is in closes too.
        return matches!(key, keyboard::Key::Named(Named::Escape)).then_some(Message::Typing(TypingMsg::Escape));
    }
    let ctrl = modifiers.control();
    // A sign typed with Shift, such as `?`, is named as typed.
    let sign = match &modified_key {
        keyboard::Key::Character(c) if !ctrl && !modifiers.alt() && c.chars().all(|c| c.is_ascii_punctuation()) => Some(c.to_string()),
        _ => None,
    };
    let name = match &key {
        keyboard::Key::Character(c) => sign.unwrap_or_else(|| c.to_string()),
        keyboard::Key::Named(named) => format!("{named:?}"),
        // Input tools type characters that belong to no key.
        keyboard::Key::Unidentified => text.as_deref().unwrap_or_default().to_string(),
    };
    let chord = chord_of(&name, ctrl, modifiers.alt(), modifiers.shift());
    // What the user cannot rebind; everything else is a command's chord.
    let step = if modifiers.shift() { 10 } else { 1 };
    let key = match &key {
        keyboard::Key::Named(Named::Escape) => Key::Escape,
        keyboard::Key::Named(Named::Enter) => Key::Enter,
        keyboard::Key::Named(Named::ArrowLeft) => Key::Arrow(-step, 0),
        keyboard::Key::Named(Named::ArrowRight) => Key::Arrow(step, 0),
        keyboard::Key::Named(Named::ArrowUp) => Key::Arrow(0, step),
        keyboard::Key::Named(Named::ArrowDown) => Key::Arrow(0, -step),
        keyboard::Key::Named(Named::Alt) => return Some(Message::AltPressed(window)),
        _ => return Some(Message::KeyPress { window, chord, key: None }),
    };
    Some(Message::KeyPress { window, chord, key: Some(key) })
}

fn unpreview(manager: &mut zentra_drawings::Manager, preview: &mut Option<(String, DrawingStyle)>) {
    if let Some((id, style)) = preview.take() {
        manager.peek(&id, |d| d.style = style);
    }
}




impl DrawingUi {
    /// What is typed in the field `key` of the dialog or a picker.
    pub fn settings_typed(&self, key: &str) -> Option<String> {
        self.typed.get(key).or_else(|| self.settings.as_ref()?.typed.get(key)).cloned()
    }

    /// Another chart takes over: an open editor keeps what was typed, and panels close.
    pub(super) fn editor_closed(&mut self, cells: &mut BTreeMap<ChartKey, Cell>, from: &ChartKey) {
        if let Some((request, content)) = self.editor.take()
            && let Some(cell) = cells.get_mut(from)
        {
            cell.merge_step = request.new;
            let drawings = &mut cell.view_state.drawings;
            drawings.typing = None;
            drawings.manager.peek(&request.id, |d| d.style.text = Some(std::mem::take(&mut self.before_edit)));
            drawings.commit_text(&request, &content.text());
        }
        self.text_panel = None;
        self.popover = None;
        self.template_name = None;
        if let Some(cell) = cells.get_mut(from) {
            if self.settings.take().is_some() {
                cell.view_state.drawings.manager.commit();
            }
            unpreview(&mut cell.view_state.drawings.manager, &mut self.preview);
        }
    }
}

impl App {
    /// Canvas geometry as last laid out.
    pub fn chart_geometry(&self) -> ChartGeometry {
        let (w, h) = self.view_state.last_plot_size;
        let size = iced::Size::new(
            w + zentra_chart::PRICE_AXIS_WIDTH,
            h + zentra_chart::TIME_AXIS_HEIGHT,
        );
        ChartGeometry::compute(size, &self.engine.panes, self.engine.options.price_scale_position)
    }

    pub(super) fn key_press(&mut self, window: window::Id, chord: Option<String>, key: Option<Key>) -> Task<Message> {
        self.focus = self.doc_window(window);
        self.refresh_active();
        // Another key: an Alt chord never opens the wheel.
        self.wheel.interrupt();
        if self.capture_shortcut(chord.as_deref(), key == Some(Key::Escape)) {
            return Task::none();
        }
        if key == Some(Key::Escape) {
            if self.swap_drag.take().is_some() || self.cancel_drag() {
                return Task::none();
            }
            if self.wheel.open.is_some() {
                return self.update_wheel(WheelMsg::Close);
            }
            if self.dismiss_top() {
                return Task::none();
            }
            if let Some(message) = self.dismiss_dialog() {
                return self.handle(message);
            }
            if self.menu.take().is_some() || self.renaming.take().is_some() {
                return Task::none();
            }
            if self.replay().is_some_and(|r| r.picking) {
                return self.handle(Message::Replay(ReplayMsg::Command(ReplayCommand::SelectBar)));
            }
        }
        if self.dialog.is_some() || self.template_name.is_some() || self.goto_input.is_some() {
            return Task::none();
        }
        if let Some(done) = self.key_in_dialog(chord.as_deref(), key) {
            return done;
        }
        // The Journal lies over the charts: no key acts on what cannot be seen.
        if self.journal_covers() {
            if chord.as_deref().is_some_and(|c| c.eq_ignore_ascii_case("ctrl+v")) {
                return self.update_journal(crate::state::journal_app::JournalMsg::Paste);
            }
            if key.is_some() {
                return Task::none();
            }
        }
        if key == Some(Key::Escape) {
            self.dismiss_ticket();
        }
        // On a new-tab page only the tab keys act: its chart cannot be seen.
        if self.home() {
            let tabs = chord.and_then(|c| self.shortcuts.resolve(&c, false)).filter(|c| c.starts_with("desktop.tabs."));
            return tabs.map_or_else(Task::none, |c| self.run_command(c));
        }
        let replay_open = self.replay().is_some();
        if self.drawing_ui.editor.is_none()
            && let Some(command) = chord.as_ref().and_then(|c| self.shortcuts.resolve(c, replay_open))
        {
            return self.run_command(command);
        }
        // What covers the charts takes no typing for them.
        let covered = self.menu.is_some() || self.backtest.full || self.backtest.setup.is_some() || self.script_ui.cover || self.wheel.open.is_some();
        if key.is_none() && !covered && self.drawing_ui.editor.is_none() && chord.as_deref().is_some_and(super::typing::is_typed) {
            return self.type_on_chart(chord.as_deref().unwrap_or_default());
        }
        if chord.as_deref().is_some_and(|c| c.eq_ignore_ascii_case("ctrl+c")) {
            let manager = &self.view_state.drawings.manager;
            let picked: Vec<Drawing> = manager.selected_ids().iter().filter_map(|id| manager.get(id).cloned()).collect();
            if !picked.is_empty() {
                self.drawing_ui.copied = picked;
            }
        }
        if chord.as_deref().is_some_and(|c| c.eq_ignore_ascii_case("ctrl+v")) {
            let mut copies = self.drawing_ui.copied.clone();
            // Another chart may not have the pane they were on.
            copies.retain(|d| self.engine.panes.has_pane(&d.pane_id));
            self.view_state.drawings.manager.paste(&copies);
        }
        if let Some(key) = key {
            self.update_drawing(DrawingMsg::Key(key));
        }
        Task::none()
    }

    /// The line lands where the pointer is; away from the chart its tool is only armed.
    fn place_at_cursor(&mut self, tool: &'static str) -> Task<Message> {
        self.update_drawing(DrawingMsg::Key(Key::Tool(tool)));
        let cross = &self.view_state.crosshair;
        if !cross.visible {
            return Task::none();
        }
        let pos = zentra_drawings::geometry::pt(f64::from(cross.x), f64::from(cross.y));
        let (w, h) = self.view_state.last_plot_size;
        let size = iced::Size::new(w + zentra_chart::PRICE_AXIS_WIDTH, h + zentra_chart::TIME_AXIS_HEIGHT);
        let crosshair = Some(cross.clone());
        let (mods, at_ms) = (Default::default(), self.now_ms() as u64);
        for input in [zentra_drawings::Input::Down { pos, mods, at_ms }, zentra_drawings::Input::Up { pos, mods }] {
            let key = self.active.clone();
            let _ = self.handle(Message::Cell(key, ChartInteraction::Drawing { input, size, crosshair: crosshair.clone() }));
        }
        Task::none()
    }

    fn run_command(&mut self, id: &str) -> Task<Message> {
        use ReplayCommand as R;
        let message = match id {
            "desktop.tabs.new" => Message::Home,
            "desktop.tabs.close" => Message::CloseTab(self.tab_id()),
            "desktop.tabs.next" | "desktop.tabs.previous" => {
                let window = self.focus.clone();
                self.doc.cycle(&window, if id == "desktop.tabs.next" { 1 } else { -1 });
                return Task::none();
            }
            "desktop.replay.toggle" => Message::Replay(ReplayMsg::Command(R::Toggle)),
            "desktop.trade.buy" => Message::Trade(TradeMsg::Lines(Side::Buy)),
            "desktop.trade.sell" => Message::Trade(TradeMsg::Lines(Side::Sell)),
            "desktop.replay.play" => Message::Replay(ReplayMsg::Command(R::Play)),
            "desktop.replay.step" => Message::Replay(ReplayMsg::Command(R::Step)),
            "desktop.replay.select" => Message::Replay(ReplayMsg::Command(R::SelectBar)),
            "desktop.replay.faster" => Message::Replay(ReplayMsg::Command(R::Faster)),
            "desktop.replay.slower" => Message::Replay(ReplayMsg::Command(R::Slower)),
            "desktop.screenshot" => Message::Screenshot,
            "desktop.view.reset" => Message::FitView,
            "desktop.view.log" | "desktop.view.percent" => {
                let mode = if id == "desktop.view.log" { PriceScaleMode::Logarithmic } else { PriceScaleMode::Percentage };
                Message::SelectScaleMode(if self.engine.options.price_scale_mode == mode { PriceScaleMode::Linear } else { mode })
            }
            "desktop.view.zoom_in" | "desktop.view.zoom_out" => {
                let width = self.view_state.last_plot_size.0;
                let factor = if id == "desktop.view.zoom_in" { 1.25 } else { 0.8 };
                Message::Chart(ChartInteraction::ZoomTime { factor, anchor_x: width, plot_width: width })
            }
            "desktop.view.pan_left" | "desktop.view.pan_right" => {
                let (width, height) = self.view_state.last_plot_size;
                let delta = if id == "desktop.view.pan_left" { 120.0 } else { -120.0 };
                if self.view_state.fling(delta) {
                    return Task::none();
                }
                Message::Chart(ChartInteraction::PanPlot { delta_x: delta, delta_y: 0.0, plot_width: width, plot_height: height })
            }
            "desktop.drawing.trendline" => Message::Drawing(DrawingMsg::Key(Key::Tool("trendline"))),
            "desktop.drawing.hline" => return self.place_at_cursor("hline"),
            "desktop.drawing.vline" => return self.place_at_cursor("vline"),
            "desktop.drawing.fib" => Message::Drawing(DrawingMsg::Key(Key::Tool("fib-retracement"))),
            "desktop.drawing.rect" => Message::Drawing(DrawingMsg::Key(Key::Tool("rect"))),
            "desktop.drawing.duplicate" => Message::Drawing(DrawingMsg::Key(Key::Duplicate)),
            "desktop.drawing.delete" => Message::Drawing(DrawingMsg::Key(Key::Delete)),
            "desktop.edit.undo" => Message::Drawing(DrawingMsg::Key(Key::Undo)),
            "desktop.edit.redo" => Message::Drawing(DrawingMsg::Key(Key::Redo)),
            "desktop.indicators.open" => {
                if self.typing.picker == Some(Picker::Indicators) {
                    return Task::none();
                }
                Message::Typing(TypingMsg::Toggle(Picker::Indicators))
            }
            "desktop.help.shortcuts" => {
                self.update_dialog(DialogMsg::OpenChart);
                self.update_dialog(DialogMsg::Pref(PrefMsg::Tab(3)));
                return Task::none();
            }
            _ => return Task::none(),
        };
        self.handle(message)
    }

    /// Records each chart's finished edits in the store and in its own history.
    pub(super) fn commit_drawings(&mut self) {
        let mut edits = Vec::new();
        for (key, cell) in self.cells.iter_mut() {
            let revision = cell.view_state.drawings.manager.revision();
            let Some(market) = cell.loaded.clone() else { continue };
            if revision == cell.seen_revision {
                continue;
            }
            cell.seen_revision = revision;
            let next = cell.view_state.drawings.manager.document();
            let step = diff(&cell.baseline, &next);
            if step.is_empty() {
                continue;
            }
            cell.baseline = next;
            cell.redo.clear();
            let step_of_cell = step.clone();
            let merge = std::mem::take(&mut cell.merge_step);
            match cell.undo.last_mut().filter(|_| merge) {
                Some(Undo::Drawings(last)) => {
                    // The new drawing and its text are one step, or none if it was dropped.
                    for (id, before, after) in step {
                        match last.iter_mut().find(|e| e.0 == id) {
                            Some(e) => e.2 = after,
                            None => last.push((id, before, after)),
                        }
                    }
                    last.retain(|e| e.1 != e.2);
                    if last.is_empty() {
                        cell.undo.pop();
                    }
                }
                _ => cell.undo.push(Undo::Drawings(step)),
            }
            if cell.undo.len() > zentra_drawings::manager::HISTORY_LIMIT {
                cell.undo.remove(0);
            }
            let (mut document, _) = self.drawing_store.document(&market);
            apply_step(&mut document, &step_of_cell, false);
            cell.doc_version = self.drawing_store.put(&market, document);
            edits.push((key.0.clone(), market, step_of_cell));
        }
        for (tab, market, step) in edits {
            self.copy_drawings(&tab, &market, &step);
        }
    }

    /// Puts what was drawn, changed or removed on `market` on the other symbols of `tab`, while
    /// its sync is on. Copies stay linked as long as the app runs.
    fn copy_drawings(&mut self, tab: &str, market: &super::drawing_store::Market, step: &super::cell::Step) {
        let on = self.doc.tab(tab).is_some_and(|t| t.workspace.sync.get(zentra_workspace::workspace::SyncLink::Drawings));
        let others: std::collections::BTreeSet<_> = self.cells.iter().filter(|(k, _)| k.0 == tab).filter_map(|(_, c)| c.loaded.clone()).filter(|m| m != market).collect();
        for (id, before, after) in step {
            let own = (market.clone(), id.clone());
            if before.is_none() && on && !others.is_empty() {
                let copies = others.iter().map(|m| (m.clone(), format!("copy-{}", crate::state::script_store::new_id())));
                self.drawing_links.push(std::iter::once(own.clone()).chain(copies).collect());
            }
            let Some(at) = self.drawing_links.iter().position(|l| l.contains(&own)) else { continue };
            for (other, copy) in self.drawing_links[at].iter().filter(|l| on && l.0 != *market && others.contains(&l.0)) {
                let (mut document, _) = self.drawing_store.document(other);
                let old = document["drawings"].as_array().and_then(|l| l.iter().find(|d| d["id"].as_str() == Some(copy))).cloned();
                // A copy removed from its own chart stays away.
                if before.is_some() && old.is_none() {
                    continue;
                }
                let new = after.clone().map(|mut d| {
                    d["id"] = serde_json::json!(copy);
                    d
                });
                apply_step(&mut document, &vec![(copy.clone(), old, new)], false);
                self.drawing_store.put(other, document);
            }
            if after.is_none() {
                self.drawing_links[at].retain(|l| *l != own);
            }
        }
    }

    /// Shows the drawing being placed on chart `from` on the other charts of its tab.
    pub(super) fn show_draft(&mut self, from: &ChartKey) {
        let on = self.doc.tab(&from.0).is_some_and(|t| t.workspace.sync.get(zentra_workspace::workspace::SyncLink::Drawings));
        let draft = self.cells.get(from).filter(|_| on).and_then(|c| c.view_state.drawings.draft());
        for (_, cell) in self.cells.iter_mut().filter(|(k, _)| k.0 == from.0 && *k != from) {
            cell.view_state.visitor.clone_from(&draft);
        }
    }

    /// Gives every chart the drawings of the market it shows.
    pub(super) fn load_drawings(&mut self) {
        let mut error = None;
        for cell in self.cells.values_mut() {
            let market = (cell.engine.symbol.ticker.clone(), cell.using_demo);
            let changed = cell.loaded.as_ref() != Some(&market);
            if !changed && cell.doc_version == self.drawing_store.version(&market) {
                continue;
            }
            if changed {
                cell.view_state.drawings.reset();
                // Drawing steps belong to the old market; indicator steps stay.
                cell.undo.retain(|e| matches!(e, Undo::Indicators { .. }));
                cell.redo.retain(|e| matches!(e, Undo::Indicators { .. }));
                if let Err(e) = self.drawing_store.open(&market) {
                    error = Some(e);
                }
            }
            let (document, version) = self.drawing_store.document(&market);
            let manager = &mut cell.view_state.drawings.manager;
            let selected = manager.selected_id().map(str::to_string);
            if let Err(e) = manager.load(&document) {
                error = Some(e);
            }
            manager.select(selected.as_deref());
            cell.baseline = manager.document();
            cell.seen_revision = manager.revision();
            cell.doc_version = version;
            cell.loaded = Some(market);
            cell.view_state.drawings_cache.clear();
        }
        if error.is_some() {
            self.last_error = error;
        }
    }

    /// Undo and redo work on the active chart's own edits.
    fn step_history(&mut self, back: bool) {
        self.view_state.drawings.cancel_gesture();
        self.commit_drawings();
        let Some(cell) = self.cells.get_mut(&self.active) else { return };
        let current = cell.indicator_list();
        let (from, to) = if back { (&mut cell.undo, &mut cell.redo) } else { (&mut cell.redo, &mut cell.undo) };
        let (Some(entry), Some(market)) = (from.pop(), cell.loaded.clone()) else { return };
        let step = match &entry {
            Undo::Drawings(step) => step,
            Undo::Indicators { added, removed, panes } => {
                let list = undo::indicators(current, added, removed, panes, back);
                to.push(entry);
                cell.apply_indicators(Some(&list));
                self.edit_chart(|rest| {
                    rest.insert("indicators".into(), list);
                });
                return;
            }
        };
        let (mut document, _) = self.drawing_store.document(&market);
        apply_step(&mut document, step, back);
        to.push(entry);
        self.drawing_store.put(&market, document);
        self.load_drawings();
    }

    /// Opens the editor asked for and schedules saving.
    pub(super) fn drawing_grab_moved(&mut self, at: iced::Point) {
        let Some((grab, last)) = &mut self.drawing_ui.grab else { return };
        let step = last.map_or(iced::Vector::ZERO, |l| at - l);
        *last = Some(at);
        if step == iced::Vector::ZERO {
            return;
        }
        match grab {
            Grab::Bar { at, most } => {
                *at = ((at.0 + step.x).clamp(4.0, most.0.max(4.0)), (at.1 + step.y).clamp(4.0, most.1.max(4.0)));
                self.view_state.drawings.manager.settings.toolbar = Some(*at);
            }
            Grab::Dialog { at } => {
                *at = (at.0 + step.x, at.1 + step.y);
                if let Some(dialog) = &mut self.drawing_ui.settings {
                    dialog.moved = *at;
                }
            }
        }
    }

    pub(super) fn after_drawing_update(&mut self) -> Task<Message> {
        if self.view_state.drawings.take_settings_request() {
            self.open_settings();
        }
        if let Some(request) = self.view_state.drawings.take_edit_request() {
            self.open_editor(request);
        }
        // The field under the toolbar is gone with the selection it was opened for.
        let selected = self.view_state.drawings.manager.selected_id().map(str::to_string);
        self.drawing_ui.text_panel.take_if(|panel| Some(&panel.0) != selected.as_ref());
        let focus = self.drawing_ui.focus_editor.take().map_or_else(Task::none, iced::widget::operation::focus);
        let settings = self.view_state.drawings.manager.settings.clone();
        if !self.drawing_store.has_unsaved(&settings) {
            return focus;
        }
        let stamp = (self.drawing_store.changes(), settings);
        // Each change is tried once; a failed write is tried again later.
        if self.drawing_ui.scheduled.as_ref() == Some(&stamp) {
            return focus;
        }
        self.drawing_ui.scheduled = Some(stamp);
        // One save waits at a time: changes that keep coming must not push it away.
        if std::mem::replace(&mut self.drawing_ui.save_waiting, true) {
            return focus;
        }
        self.drawing_ui.save_generation += 1;
        let generation = self.drawing_ui.save_generation;
        let save = Task::perform(
            async { tokio::time::sleep(Duration::from_millis(500)).await },
            move |_| Message::Drawing(DrawingMsg::Save(generation)),
        );
        Task::batch([focus, save])
    }

    pub(super) fn save_drawings(&mut self) -> bool {
        let settings = self.view_state.drawings.manager.settings.clone();
        let result = self.drawing_store.flush(&settings, self.demo);
        let ok = result.is_ok();
        if let Err(e) = result {
            self.last_error = Some(e);
        }
        ok
    }

    pub(crate) fn open_editor(&mut self, request: EditRequest) {
        self.close_editor(true);
        let drawings = &mut self.view_state.drawings;
        let Some(d) = drawings.manager.get(&request.id) else { return };
        // A new text starts empty; a new callout keeps its first word.
        let current = if request.new && d.tool == "text" { String::new() } else { d.style.text.clone().unwrap_or_default() };
        drawings.typing = Some(request.id.clone());
        drawings.manager.peek(&request.id, |d| d.style.text = Some(current.clone()));
        let mut content = text_editor::Content::with_text(&current);
        content.perform(text_editor::Action::Move(text_editor::Motion::DocumentEnd));
        self.drawing_ui.before_edit = current;
        self.drawing_ui.editor = Some((request, content));
        self.drawing_ui.focus_editor = Some(EDITOR_ID);
    }

    pub(super) fn close_editor(&mut self, save: bool) {
        let Some((request, content)) = self.drawing_ui.editor.take() else { return };
        if request.new {
            // The drawing was recorded when it was placed; its text belongs to that step.
            self.commit_drawings();
            self.merge_step = true;
        }
        let before = std::mem::take(&mut self.drawing_ui.before_edit);
        let drawings = &mut self.view_state.drawings;
        drawings.typing = None;
        // What was typed showed at once; saving it is one step from the words before.
        drawings.manager.peek(&request.id, |d| d.style.text = Some(before.clone()));
        let after = if save { content.text() } else { before.clone() };
        if request.new || after.trim_end() != before || (drawings.manager.get(&request.id).is_some_and(|d| d.tool == "text") && after.trim().is_empty()) {
            drawings.commit_text(&request, &after);
        } else {
            // A style set meanwhile was saved with the words typed so far.
            drawings.manager.amend(&request.id, |_| ());
        }
    }

    /// Whether a text is being typed: leaving it keeps the words, while a callout takes back its old ones.
    fn typing_text(&self) -> bool {
        let id = self.drawing_ui.editor.as_ref().map(|e| e.0.id.as_str());
        id.and_then(|id| self.view_state.drawings.manager.get(id)).is_some_and(|d| d.tool == "text")
    }

    fn selected(&self) -> Option<&Drawing> {
        self.view_state.drawings.manager.selected()
    }

    /// Every selected drawing, in one step.
    fn restyle(&mut self, f: impl Fn(&mut DrawingStyle)) {
        let manager = &mut self.view_state.drawings.manager;
        let ids = manager.selected_ids();
        manager.edit_all(&ids, |d| f(&mut d.style));
    }



    fn unpreview(&mut self) {
        if let Some((id, style)) = self.drawing_ui.preview.take() {
            self.view_state.drawings.manager.peek(&id, |d| d.style = style);
        }
    }

    pub fn open_settings(&mut self) {
        if self.drawing_ui.settings.is_some() {
            return;
        }
        self.drawing_ui.text_panel = None;
        let manager = &mut self.view_state.drawings.manager;
        let Some(d) = manager.selected() else { return };
        let (id, tool_id, text) = (d.id.clone(), d.tool.clone(), d.style.text.clone().unwrap_or_default());
        manager.select(Some(&id));
        // The whole visit is one undo step.
        manager.begin();
        let tab = self.drawing_ui.tabs.get(&tool_id).copied();
        self.drawing_ui.popover = None;
        self.drawing_ui.settings = Some(SettingsBox { tab, moved: (0.0, 0.0), text: text_editor::Content::with_text(&text), typed: HashMap::new() });
    }

    pub fn close_settings(&mut self, keep: bool) {
        if self.drawing_ui.settings.is_none() {
            return;
        }
        self.drawing_ui.settings = None;
        self.drawing_ui.popover = None;
        self.drawing_ui.template_name = None;
        self.unpreview();
        let manager = &mut self.view_state.drawings.manager;
        if keep {
            manager.commit();
        } else {
            manager.cancel();
        }
    }




    pub(super) fn update_drawing(&mut self, msg: DrawingMsg) {
        use DrawingMsg as M;
        if self.drawing_ui.editor.is_some() {
            match msg {
                M::Key(Key::Escape) => return self.close_editor(self.typing_text()),
                M::Key(_) => return,
                // The toolbar restyles what is being typed.
                M::TextAction(_) | M::TextSave | M::TextCancel | M::Save(_) | M::Popover(_) | M::Set(..) | M::TextSize(_) | M::Bold | M::Italic | M::Width(_) | M::LineStyle(_) | M::Typed(..) => {}
                _ => self.close_editor(true),
            }
        }
        // The dialog keeps its changes when something else is done.
        if matches!(msg, M::Key(Key::Escape)) {
            if self.drawing_ui.template_name.take().is_some() {
                return;
            }
            if self.drawing_ui.popover.take().is_some() {
                self.unpreview();
                return;
            }
            if self.drawing_ui.settings.is_some() {
                self.close_settings(false);
                return;
            }
        }
        if matches!(msg, M::Key(Key::Enter)) && self.drawing_ui.settings.is_some() {
            self.close_settings(true);
            return;
        }
        if matches!(msg, M::Tool(_) | M::Mode(_) | M::Undo | M::Redo | M::RemoveAll | M::Select(_) | M::Key(Key::Undo | Key::Redo | Key::Tool(_) | Key::Delete | Key::Duplicate)) {
            self.close_settings(true);
        }
        if matches!(msg, M::Key(Key::Escape)) && self.drawing_ui.open_group.take().is_some() {
            return;
        }
        if matches!(msg, M::Key(Key::Escape)) && std::mem::take(&mut self.drawing_ui.open_magnet) {
            return;
        }
        // Starring a tool leaves its list open.
        if !matches!(msg, M::OpenGroup(_) | M::Star(_) | M::Save(_)) {
            self.drawing_ui.open_group = None;
        }
        if !matches!(msg, M::OpenMagnet | M::Save(_)) {
            self.drawing_ui.open_magnet = false;
        }
        match msg {
            M::Star(id) => {
                let list = &mut self.view_state.drawings.manager.settings.favourites;
                match list.iter().position(|f| f == id) {
                    Some(at) => {
                        list.remove(at);
                    }
                    None => list.push(id.to_string()),
                }
            }
            M::Tool(id) => {
                let Some(t) = tool(id) else { return };
                self.drawing_ui.last_tool.insert(rail_key(t) as u8, t.id);
                let drawings = &mut self.view_state.drawings;
                let next = (drawings.manager.tool() != Some(t.id)).then_some(t.id);
                drawings.set_tool(next);
                self.drawing_ui.popover = None;
                    }
            M::Mode(mode) => {
                let drawings = &mut self.view_state.drawings;
                drawings.set_mode(if drawings.mode() == mode { zentra_drawings::Mode::Pointer } else { mode });
                self.drawing_ui.popover = None;
            }
            M::OpenGroup(group) => {
                self.drawing_ui.open_group = (self.drawing_ui.open_group != Some(group)).then_some(group);
            }
            M::ToggleMagnet => {
                let on = if self.drawing_ui.strong_magnet { Magnet::Strong } else { Magnet::Weak };
                let was = self.view_state.drawings.manager.settings.magnet;
                if was != Magnet::Off {
                    self.drawing_ui.strong_magnet = was == Magnet::Strong;
                }
                self.view_state.drawings.manager.settings.magnet = if was == Magnet::Off { on } else { Magnet::Off };
            }
            M::SetMagnet(magnet) => {
                if magnet != Magnet::Off {
                    self.drawing_ui.strong_magnet = magnet == Magnet::Strong;
                }
                self.view_state.drawings.manager.settings.magnet = magnet;
            }
            M::OpenMagnet => self.drawing_ui.open_magnet = !self.drawing_ui.open_magnet,
            M::ToggleKeep => {
                let s = &mut self.view_state.drawings.manager.settings;
                s.keep_drawing = !s.keep_drawing;
            }
            M::LockAll => self.view_state.drawings.manager.toggle_lock_all(),
            M::HideAll => self.view_state.drawings.manager.toggle_hide_all(),
            M::RemoveAll => {
                self.view_state.drawings.cancel_gesture();
                self.view_state.drawings.manager.clear();
            }
            M::Undo => self.step_history(true),
            M::Redo => self.step_history(false),
            M::Key(key) => {
                let ui = &mut self.drawing_ui;
                if key == Key::Escape && (ui.popover.is_some()) {
                    ui.popover = None;
                                        return;
                }
                if let Key::Tool(id) = key
                    && let Some(t) = tool(id)
                {
                    ui.last_tool.insert(rail_key(t) as u8, t.id);
                }
                match key {
                    Key::Undo => self.step_history(true),
                    Key::Redo => self.step_history(false),
                    _ => self.drawing_key(key),
                }
            }
            M::Select(id) => self.view_state.drawings.manager.select(Some(&id)),
            M::ToggleHidden(id) => self.view_state.drawings.manager.edit(&id, |d| d.visible = !d.visible),
            M::ToggleLocked(id) => {
                let manager = &mut self.view_state.drawings.manager;
                let Some(lock) = manager.get(&id).map(|d| !d.locked) else { return };
                let mut ids = manager.selected_ids();
                if !ids.contains(&id) {
                    ids = vec![id];
                }
                manager.edit_all(&ids, |d| d.locked = lock);
            }
            M::Remove(id) => {
                self.close_settings(true);
                self.view_state.drawings.cancel_gesture();
                let manager = &mut self.view_state.drawings.manager;
                let mut ids = manager.selected_ids();
                if !ids.contains(&id) {
                    ids = vec![id];
                }
                manager.remove_all(&ids);
            }
            M::Duplicate => self.drawing_key(Key::Duplicate),
            M::Popover(p) => {
                self.unpreview();
                self.drawing_ui.typed.clear();
                self.drawing_ui.settings.iter_mut().for_each(|d| {
                    d.typed.remove("hex");
                });
                self.drawing_ui.popover = (self.drawing_ui.popover != Some(p)).then_some(p);
            }
            M::Width(w) => self.restyle(|s| s.line_width = Some(w)),
            M::Choice(v) => self.restyle(|s| s.choice = Some(v.into())),
            M::TextSize(v) => self.restyle(|s| s.font_size = Some(v)),
            M::Bold => self.restyle(|s| s.bold = Some(s.bold != Some(true))),
            M::Italic => self.restyle(|s| s.italic = Some(s.italic != Some(true))),
            M::MarkerSize(v) => self.restyle(|s| s.marker_size = Some(v)),
            M::Mach(v) => self.restyle(|s| s.mach = Some(v)),
            M::Count(n) => self.restyle(|s| s.levels = Some(zentra_drawings::tools::sonic_circles(n))),
            M::LineStyle(l) => self.restyle(|s| s.line_style = Some(l.into())),
            M::EditText => {
                self.drawing_ui.popover = None;
                let open = self.selected().map(|d| (d.id.clone(), d.style.text.clone().unwrap_or_default()));
                if self.drawing_ui.text_panel.take().is_none()
                    && let Some((id, current)) = open
                {
                    self.drawing_ui.text_panel = Some((id, text_editor::Content::with_text(&current)));
                    self.drawing_ui.focus_editor = Some(PANEL_ID);
                }
            }
            M::PanelText(action) => {
                if let Some((_, content)) = &mut self.drawing_ui.text_panel {
                    let typed = action.is_edit();
                    content.perform(action);
                    if typed {
                        let text = content.text().trim_end().to_string();
                        self.restyle(|s| s.text = Some(text.clone()));
                    }
                }
            }
            M::PanelDone => {
                self.drawing_ui.text_panel = None;
                self.view_state.drawings.manager.select(None);
            }
            M::TextAction(action) => {
                if let Some((request, content)) = &mut self.drawing_ui.editor {
                    content.perform(action);
                    let (id, text) = (request.id.clone(), content.text().trim_end_matches('\r').to_string());
                    self.view_state.drawings.manager.peek(&id, |d| d.style.text = Some(text));
                }
            }
            M::TextSave => self.close_editor(true),
            M::TextCancel => self.close_editor(self.typing_text()),
            M::ResetDefault | M::ApplyDefault => {
                self.unpreview();
                for id in self.view_state.drawings.manager.selected_ids() {
                    let Some(d) = self.view_state.drawings.manager.get(&id) else { continue };
                    let mut style = zentra_drawings::default_style(&d.tool);
                    style.text = d.style.text.clone();
                    self.view_state.drawings.manager.edit(&id, |d| d.style = style);
                }
                self.drawing_ui.popover = None;
            }
            M::Set(key, value) => {
                let level = key.strip_prefix('c').and_then(|i| i.parse::<usize>().ok());
                match level {
                    Some(i) => self.level_colour(i, value.as_str()),
                    None => {
                        let tool_id = self.selected().map(|d| d.tool.clone()).unwrap_or_default();
                        self.restyle(|s| set_tool_style(&tool_id, s, key, &value));
                    }
                }
                // A choice closes its list; a colour or a line's look stays open.
                if matches!(key, "hAlign" | "vAlign" | "extend" | "statsPosition" | "qtyPrecision" | "riskUnit" | "until" | "zone" | "placement" | "volumeMode" | "fontSize") {
                    self.drawing_ui.popover = None;
                }
            }
            M::Grip(grab) => self.drawing_ui.grab = Some((grab, None)),
            M::OpenSettings => self.open_settings(),
            M::SettingsTab(tab) => {
                let tool_id = self.selected().map(|d| d.tool.clone());
                if let (Some(dialog), Some(tool_id)) = (&mut self.drawing_ui.settings, tool_id) {
                    dialog.tab = Some(tab);
                    self.drawing_ui.tabs.insert(tool_id, tab);
                    self.drawing_ui.popover = None;
                }
            }
            M::SettingsOk => self.close_settings(true),
            M::SettingsCancel => self.close_settings(false),
            M::Typed(key, typed) => {
                let value = typed.trim().parse::<f64>().ok().filter(|v| v.is_finite());
                if key == "hex" {
                    let t = typed.trim().to_lowercase();
                    let valid = t.strip_prefix('#').is_some_and(|h| (h.len() == 6 || h.len() == 8) && h.bytes().all(|b| b.is_ascii_hexdigit()));
                    let target = match self.drawing_ui.popover {
                        Some(Popover::Dialog(key)) => Some(key),
                        Some(Popover::Color) => Some("color"),
                        Some(Popover::Fill) => Some("fillColor"),
                        Some(Popover::TextColor) => Some("textColor"),
                        Some(Popover::FillUp) => Some("profitColor"),
                        Some(Popover::FillDown) => Some("stopColor"),
                        _ => None,
                    };
                    if valid && let Some(target) = target {
                        self.restyle(|s| set_style(s, target, &serde_json::json!(t)));
                    }
                } else if let Some(v) = value {
                    self.typed_number(key, v);
                }
                self.drawing_ui.typed.clear();
                if self.drawing_ui.settings.is_none() {
                    self.drawing_ui.typed.insert(key, typed);
                } else if let Some(dialog) = &mut self.drawing_ui.settings {
                    // One field is typed in at a time; the others follow the drawing.
                    dialog.typed.clear();
                    dialog.typed.insert(key, typed);
                }
            }
            M::DialogText(action) => {
                if let Some(dialog) = &mut self.drawing_ui.settings {
                    dialog.text.perform(action);
                    let text = dialog.text.text().trim_end().to_string();
                    self.restyle(|s| s.text = (!text.is_empty()).then(|| text.clone()));
                }
            }
            msg @ (M::Preview(_)
            | M::ApplyStyle(_)
            | M::TemplateAsk
            | M::TemplateNamed(_)
            | M::TemplateSubmit
            | M::TemplateAnswer(_)
            | M::TemplateDelete(_)
            | M::TemplateCancel) => self.update_templates(msg),
            M::CreateAlert => {
                if let Some(entry) = self.selected().and_then(|d| d.anchors.first()).map(|a| a.price) {
                    self.update_trade(TradeMsg::AddAlert(entry));
                }
            }
            M::LimitOrder => {
                // Fills the ticket only; sending it takes the panel's own button and the gate.
                if let Some(d) = self.selected()
                    && let [entry, stop, target] = d.anchors[..]
                {
                    let long = d.tool == "position";
                    self.fill_ticket(long, entry.price, stop.price, target.price);
                }
            }
            M::Front | M::Back => {
                let manager = &mut self.view_state.drawings.manager;
                if let Some(id) = manager.selected_id().map(str::to_string) {
                    if matches!(msg, M::Front) {
                        manager.bring_to_front(&id);
                    } else {
                        manager.send_to_back(&id);
                    }
                }
                self.drawing_ui.popover = None;
            }
            M::Save(generation) => {
                if generation == self.drawing_ui.save_generation {
                    self.drawing_ui.save_waiting = false;
                    self.save_drawings();
                }
            }
        }
        // Panels belong to one drawing.
    }

    pub(super) fn select_under(&mut self, at: zentra_drawings::Pt) {
        let geom = self.chart_geometry();
        let cell: &mut Cell = self;
        let chart = drawing_chart(&cell.engine, &geom);
        cell.view_state.drawings.select_under(&chart, at);
    }

    fn drawing_key(&mut self, key: Key) {
        let geom = self.chart_geometry();
        let cell: &mut Cell = self;
        let chart = drawing_chart(&cell.engine, &geom);
        cell.view_state.drawings.key(&chart, key);
    }

    /// Asks once per timeframe for the bars the magnifiers on screen show. With the reference
    /// data they come from the program itself.
    // shortcut: fetched once per symbol, not followed live; refetch on new bars if that matters.
    pub(super) fn feed_magnifiers(&mut self, reference: bool) {
        let mut wanted = Vec::new();
        for (key, cell) in self.cells.iter_mut() {
            let interval = zentra_core::timeframe_to_ms(&cell.engine.timeframe) as f64;
            for d in cell.view_state.drawings.manager.all().iter().filter(|d| d.tool == "magnifier") {
                let Some((tf, _)) = magnifier_timeframe(d.style.choice.as_deref(), interval) else { continue };
                let cache = &cell.view_state.drawings.cache;
                let custom = super::reference::is_custom();
                if (!reference || custom) && cache.finer(tf).is_some() || !reference && cell.data_source != DataSource::Live {
                    continue;
                }
                let symbol = cell.engine.symbol.ticker.clone();
                cache.set_finer(tf, if reference { super::reference::bars(&symbol, tf) } else { Vec::new() });
                if !reference {
                    wanted.push((key.clone(), symbol, tf));
                }
            }
        }
        for (key, symbol, tf) in wanted {
            let request = zentra_indicators::Request { symbol, timeframe: tf.into(), limit: 5000, from: None, to: None };
            self.send(Mt5Command::Fetch { key, instance: format!("{MAGNIFIER}{tf}"), id: 0, requests: vec![request] });
        }
    }


}
