//! The link between the main window and a popped-out one. Each side feeds its own changes in and
//! sends what comes back; a change taken from the other side is never sent back.

use serde_json::Value;

use crate::workspace::{SyncLink, SyncSettings};

/// The links that reach across windows: the main window's switches decide.
pub const WINDOW_LINKS: [SyncLink; 3] = [SyncLink::Symbol, SyncLink::Timeframe, SyncLink::Crosshair];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    Main,
    Popout,
}

/// What both windows always share, whatever the switches say.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Prefs {
    pub drawing_favorites: Vec<String>,
    pub timeframe_favorites: Vec<String>,
    pub symbol_favorites: Vec<String>,
    pub indicator_favorites: Vec<String>,
    pub indicator_templates: Value,
    pub drawing_templates: Value,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Msg {
    Hello,
    Prefs(Prefs),
    Links(Vec<SyncLink>),
    Symbol(String),
    Timeframe(String),
    Crosshair { time: Option<i64>, price: Option<f64>, symbol: String },
}

/// What the receiving window has to do.
#[derive(Debug, Clone, PartialEq)]
pub enum Effect {
    SetSymbol(String),
    SetTimeframe(String),
    SetPrefs(Prefs),
    /// A ghost crosshair on every chart, the price only on charts of `symbol` (see [`ghost_price`]).
    Ghost { time: Option<i64>, price: Option<f64>, symbol: String },
}

pub fn ghost_price(chart_symbol: &str, symbol: &str, price: Option<f64>) -> Option<f64> {
    price.filter(|_| chart_symbol == symbol)
}

#[derive(Debug, Clone)]
pub struct Link {
    role: Role,
    /// A pop-out's copy of the main window's switches.
    links: Vec<SyncLink>,
    symbol: String,
    timeframe: String,
    prefs: Prefs,
}

impl Link {
    /// Returns the link and what to send first.
    pub fn new(role: Role, symbol: &str, timeframe: &str, prefs: Prefs) -> (Self, Vec<Msg>) {
        let link = Self { role, links: Vec::new(), symbol: symbol.into(), timeframe: timeframe.into(), prefs };
        let first = if role == Role::Popout { vec![Msg::Hello] } else { Vec::new() };
        (link, first)
    }

    fn on(&self, sync: &SyncSettings, link: SyncLink) -> bool {
        match self.role {
            Role::Main => sync.get(link),
            Role::Popout => self.links.contains(&link),
        }
    }

    fn links_msg(sync: &SyncSettings) -> Msg {
        Msg::Links(WINDOW_LINKS.into_iter().filter(|&l| sync.get(l)).collect())
    }

    /// This window's active chart or switches changed.
    pub fn state_changed(&mut self, sync: &SyncSettings, symbol: &str, timeframe: &str) -> Vec<Msg> {
        let mut out = Vec::new();
        if self.symbol != symbol && self.on(sync, SyncLink::Symbol) {
            self.symbol = symbol.into();
            out.push(Msg::Symbol(symbol.into()));
        }
        if self.timeframe != timeframe && self.on(sync, SyncLink::Timeframe) {
            self.timeframe = timeframe.into();
            out.push(Msg::Timeframe(timeframe.into()));
        }
        if self.role == Role::Main {
            out.push(Self::links_msg(sync));
        }
        out
    }

    pub fn prefs_changed(&mut self, prefs: &Prefs) -> Option<Msg> {
        if *prefs == self.prefs {
            return None;
        }
        self.prefs = prefs.clone();
        Some(Msg::Prefs(prefs.clone()))
    }

    pub fn crosshair(&self, sync: &SyncSettings, time: Option<i64>, price: Option<f64>, symbol: &str) -> Option<Msg> {
        self.on(sync, SyncLink::Crosshair).then(|| Msg::Crosshair { time, price, symbol: symbol.into() })
    }

    /// Takes a message of the other window; returns what to do here and what to answer.
    pub fn receive(&mut self, sync: &SyncSettings, symbol: &str, timeframe: &str, msg: Msg) -> (Vec<Effect>, Vec<Msg>) {
        let mut effects = Vec::new();
        let mut reply = Vec::new();
        match msg {
            Msg::Hello if self.role == Role::Main => {
                reply.push(Self::links_msg(sync));
                reply.push(Msg::Prefs(self.prefs.clone()));
            }
            Msg::Hello => {}
            Msg::Prefs(prefs) => {
                if prefs != self.prefs {
                    self.prefs = prefs.clone();
                    effects.push(Effect::SetPrefs(prefs));
                }
            }
            Msg::Links(links) if self.role == Role::Popout => {
                self.links = links;
                if !self.links.contains(&SyncLink::Crosshair) {
                    effects.push(Effect::Ghost { time: None, price: None, symbol: String::new() });
                }
            }
            Msg::Links(_) => {}
            Msg::Symbol(v) => {
                if self.on(sync, SyncLink::Symbol) && v != symbol {
                    self.symbol.clone_from(&v);
                    effects.push(Effect::SetSymbol(v));
                }
            }
            Msg::Timeframe(v) => {
                if self.on(sync, SyncLink::Timeframe) && v != timeframe {
                    self.timeframe.clone_from(&v);
                    effects.push(Effect::SetTimeframe(v));
                }
            }
            Msg::Crosshair { time, price, symbol } => {
                if self.on(sync, SyncLink::Crosshair) {
                    effects.push(Effect::Ghost { time, price, symbol });
                }
            }
        }
        (effects, reply)
    }
}
