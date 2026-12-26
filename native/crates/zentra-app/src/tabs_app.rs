//! The tab strip: new-tab pages, tools that fill a tab, and dragging a tab to another place.

use iced::Point;

use zentra_workspace::app::Tab;

use super::i18n::msg;
use super::{App, RightPanel, platform_app};

/// The tools a tab can hold as its whole page, by the id the document keeps.
pub const TOOLS: [(&str, RightPanel); 4] =
    [("backtest", RightPanel::Backtest), ("journal", RightPanel::Journal), ("script", RightPanel::Script), ("strategies", RightPanel::Strategies)];

/// The brand mark's room in the header; the platform's button follows it.
pub const LEFT: f32 = 42.0;
/// The line between that button and the tabs, with the room around it.
pub const SEAM: f32 = 17.0;
/// The room between two tabs.
pub const GAP: f32 = 4.0;
/// A press that travels less than this is a click.
const TRAVEL: f32 = 5.0;

/// The interval and chart count are quieter than the symbol by weight.
pub const QUIET: iced::Font = zentra_chart::weight(zentra_chart::TABULAR, crate::theme::MEDIUM);
/// The tab strip's id: it scrolls when the tabs do not fit.
pub const STRIP: &str = "tab-strip";
/// Room each tab keeps at its end for its cross, which shows while the pointer is on the tab.
const CROSS_ROOM: f32 = 28.0;
pub const NAMING: f32 = 140.0;

/// How wide the button with the platform's name is.
pub fn platform_width(app: &App) -> f32 {
    let name = zentra_chart::width_in(platform_app::name(app.platform), 12.0, zentra_chart::weight(zentra_chart::TABULAR, crate::theme::SEMIBOLD));
    9.0 + 15.0 + 7.0 + name.ceil() + 7.0 + 9.0 + 9.0
}

/// Where the first tab starts in the header.
pub fn left(app: &App) -> f32 {
    LEFT + platform_width(app) + SEAM
}

/// A tab's words: what it shows, its interval when another tab has the same symbol, and how many
/// charts it holds.
pub fn words(app: &App, tab: &Tab) -> (String, Option<String>, Option<String>) {
    if tab.home {
        return (msg("home.title", "New tab").into(), None, None);
    }
    if let Some(tool) = app.tool_of(&tab.id) {
        return (tool_name(tool).into(), None, None);
    }
    let charts = tab.workspace.charts().len();
    (app.tab_label(tab), app.tab_interval(tab), (charts > 1).then(|| charts.to_string()))
}

fn tool_name(tool: RightPanel) -> &'static str {
    match tool {
        RightPanel::Backtest => msg("toolbar.backtest", "Backtest"),
        RightPanel::Journal => msg("toolbar.journal", "Journal"),
        RightPanel::Script => msg("toolbar.script", "Script"),
        _ => msg("toolbar.strategies", "Strategies"),
    }
}

/// How wide a tab is among `count`; dragging one finds its new place from this.
pub fn tab_width(app: &App, tab: &Tab, count: usize) -> f32 {
    if app.renaming.as_ref().is_some_and(|(id, _)| *id == tab.id) {
        return NAMING;
    }
    let (name, interval, charts) = words(app, tab);
    let mut width = 9.0 + 16.0 + 7.0 + zentra_chart::text_width_bold(&name, 12.0).min(150.0);
    if let Some(interval) = interval {
        width += 7.0 + zentra_chart::width_in(&interval, 12.0, QUIET);
    }
    if let Some(charts) = charts {
        width += 7.0 + 12.0 + zentra_chart::width_in(&charts, 12.0, QUIET);
    }
    width + if count > 1 { CROSS_ROOM } else { 9.0 }
}

/// What to put back once a tool's tab is no longer in front.
#[derive(Debug, Clone)]
pub struct ToolFront {
    tab: String,
    before: RightPanel,
    covers: [bool; 4],
}

#[derive(Debug, Clone)]
pub struct TabDrag {
    pub id: String,
    /// It was in front already: a click searches a symbol.
    front: bool,
    from: Option<f32>,
    pub moving: bool,
}

impl App {
    /// Whether the window shows a new-tab page.
    pub fn home_in(&self, window: &str) -> bool {
        self.doc.windows.iter().any(|w| w.id == window && w.active_tab().home)
    }

    pub fn home(&self) -> bool {
        self.home_in(&self.focus)
    }

    pub fn tool_of(&self, tab: &str) -> Option<RightPanel> {
        let tool = self.doc.tab(tab)?.tool.as_deref()?;
        TOOLS.iter().find(|t| t.0 == tool).map(|t| t.1)
    }

    /// The tool filling the tab in front.
    pub fn front_tool(&self) -> Option<RightPanel> {
        self.tool_of(&self.tab_id())
    }

    /// How much of the window the drawing toolbar takes.
    pub fn rail_width(&self) -> f32 {
        if self.front_tool().is_some() {
            0.0
        } else if self.rail_hidden {
            14.0
        } else {
            44.0
        }
    }

    fn covers(&mut self) -> [&mut bool; 4] {
        [&mut self.backtest.full, &mut self.journal.maximized, &mut self.script_ui.cover, &mut self.strategies.maximized]
    }

    /// A pick on the new-tab page: the tool fills the tab, or its own tab comes to front.
    pub(super) fn pick_tool(&mut self, panel: RightPanel) {
        let tab = self.tab_id();
        let main = self.focus == self.doc.windows[0].id;
        let id = TOOLS.iter().find(|t| t.1 == panel).map(|t| t.0);
        if !self.home() || !main || id.is_none() {
            self.doc.fill(&tab, None);
            self.right_panel = panel;
            return;
        }
        match self.tool_tab(panel) {
            Some(open) => {
                self.doc.close_tab(&tab);
                self.doc.select(&open);
            }
            None => {
                self.doc.fill(&tab, id);
            }
        }
    }

    fn tool_tab(&self, panel: RightPanel) -> Option<String> {
        self.doc.windows[0].tabs.iter().find(|t| self.tool_of(&t.id) == Some(panel)).map(|t| t.id.clone())
    }

    /// Keeps the side panel at the tool of the tab in front, over the whole page.
    pub(super) fn follow_tool_tab(&mut self) {
        let tab = self.tab_id();
        let Some(mut panel) = self.front_tool() else {
            if let Some(front) = self.tool_front.take() {
                self.right_panel = front.before;
                for (now, before) in self.covers().into_iter().zip(front.covers) {
                    *now = before;
                }
            }
            return;
        };
        match self.tool_front.clone() {
            None => {
                let covers = self.covers().map(|c| *c);
                self.tool_front = Some(ToolFront { tab, before: self.right_panel, covers });
            }
            Some(front) if front.tab != tab => {
                if let Some(front) = &mut self.tool_front {
                    front.tab = tab;
                }
            }
            Some(_) if self.right_panel == RightPanel::None => {
                // Its panel was closed: the tab is a new-tab page again.
                if self.doc.to_home(&tab) {
                    return self.follow_tool_tab();
                }
            }
            // A tool opened from this one goes to its own tab.
            Some(_) if self.right_panel != panel && TOOLS.iter().any(|t| t.1 == self.right_panel) => {
                panel = self.right_panel;
                let open = self.tool_tab(panel).or_else(|| {
                    let main = self.doc.windows[0].id.clone();
                    let id = self.doc.add_home(&main)?;
                    self.doc.fill(&id, TOOLS.iter().find(|t| t.1 == panel).map(|t| t.0));
                    Some(id)
                });
                if let (Some(open), Some(front)) = (open, &mut self.tool_front) {
                    self.doc.select(&open);
                    front.tab = open;
                }
            }
            Some(_) => {}
        }
        self.right_panel = panel;
        for cover in self.covers() {
            *cover = true;
        }
    }

    pub(super) fn press_tab(&mut self, id: String) {
        let front = self.tab_id() == id;
        self.renaming = None;
        self.menu = None;
        self.doc.select(&id);
        self.tab_drag = Some(TabDrag { id, front, from: None, moving: false });
    }

    pub(super) fn drag_tab(&mut self, at: Point) {
        let Some(drag) = &mut self.tab_drag else { return };
        let from = *drag.from.get_or_insert(at.x);
        if !drag.moving && (at.x - from).abs() < TRAVEL {
            return;
        }
        drag.moving = true;
        let id = drag.id.clone();
        let Some(window) = self.doc.windows.iter().find(|w| w.tabs.iter().any(|t| t.id == id)) else { return };
        let mut x = left(self) - self.tab_scroll;
        let mut to = 0;
        for tab in window.tabs.iter() {
            let width = tab_width(self, tab, window.tabs.len());
            if tab.id != id && at.x >= x + width / 2.0 {
                to += 1;
            }
            x += width + GAP;
        }
        self.doc.reorder(&id, to);
    }

    /// Ends a press on a tab; returns whether it was a click on the one in front.
    pub(super) fn drop_tab(&mut self) -> bool {
        self.tab_drag.take().is_some_and(|d| d.front && !d.moving && self.doc.tab(&d.id).is_some_and(|t| !t.home && t.tool.is_none()))
    }

    /// Another tab shows the same symbol, so this one tells its interval too.
    pub fn tab_interval(&self, tab: &Tab) -> Option<String> {
        let chart = tab.workspace.active();
        let twin = self.doc.windows.iter().flat_map(|w| w.tabs.iter()).any(|t| t.id != tab.id && !t.home && t.tool.is_none() && t.workspace.active().symbol == chart.symbol);
        (tab.name.is_none() && twin).then(|| zentra_core::format_timeframe_label(&chart.timeframe))
    }
}
