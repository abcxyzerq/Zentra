//! What the app asks of its data source and what it hears back, whichever platform it is on.

use std::collections::BTreeSet;

use serde_json::Value;
use tokio::sync::mpsc;
use zentra_backend::mt5_client::{FeedBar, FeedSymbol, Mt5Status};
use zentra_indicators::Request;
use zentra_trading::route::{Failure, LiveOrder};

use crate::mt5_sub::AlgoEvent;

/// Commands sent from the UI thread to the feed worker.
#[derive(Debug)]
pub enum FeedCommand {
    LoadBars { symbol: String, tf: String, limit: usize },
    LoadOlderBars {
        symbol: String,
        tf: String,
        to_ms: i64,
        limit: usize,
    },
    #[allow(dead_code)]
    ListSymbols { query: Option<String> },
    LoadInfo { symbol: String },
    Subscribe { symbol: String, tf: String },
    Unsubscribe { symbol: String, tf: String },
    /// The markets some chart on screen shows: live bars of the others are held back.
    Watch(BTreeSet<(String, String)>),
    /// Built by the gate only; sent once.
    Trade(LiveOrder),
    /// `snapshot` requests, answered together.
    Snapshot(Vec<Value>),
    /// A page of deals, for the day's starting balance or the closed trades.
    Deals { day: bool, request: Value },
    /// A page of deals for the Journal.
    JournalDeals { number: u64, request: Value },
    /// Every bar of a range for a backtest, loaded in pages, with the symbol's details.
    BacktestBars { number: u64, symbol: String, tf: String, from_ms: i64, to_ms: i64 },
    /// The other markets an indicator reads.
    Fetch { key: (String, String), instance: String, id: u64, requests: Vec<Request> },
}

/// Events emitted from the feed worker back to the UI thread.
#[derive(Debug, Clone)]
pub enum FeedEvent {
    Connected(mpsc::UnboundedSender<FeedCommand>),
    /// Another program holds the ports; a message on the sender looks again.
    PortsTaken(mpsc::Sender<()>),
    Status(Mt5Status),
    Symbols(Vec<FeedSymbol>),
    SymbolInfo(FeedSymbol),
    Bars {
        symbol: String,
        tf: String,
        bars: Vec<FeedBar>,
    },
    /// This market could not be loaded; the others still can.
    BarsFailed {
        symbol: String,
        tf: String,
        error: String,
    },
    OlderBars {
        symbol: String,
        tf: String,
        bars: Vec<FeedBar>,
    },
    LiveBar {
        symbol: String,
        tf: String,
        bar: FeedBar,
    },
    /// Live bars gathered since the last batch, the latest state of each.
    LiveBars(Vec<(String, String, FeedBar)>),
    /// Positions or orders changed in the terminal.
    TradeChanged,
    Error(String),
    Traded { id: u64, result: Result<Value, Failure> },
    Snapshots(Vec<Result<Value, String>>),
    Deals { day: bool, reply: Result<Value, String> },
    JournalDeals { number: u64, reply: Result<Value, String> },
    Fetched { key: (String, String), instance: String, id: u64, bars: Vec<Vec<FeedBar>> },
    BacktestBars { number: u64, reply: Result<(Vec<FeedBar>, Option<Value>), String> },
    Algo(AlgoEvent),
}
