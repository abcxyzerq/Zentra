//! The journal's saved text. The app reads and writes the file; this decides what may be written.

use crate::model::{account_key, from_legacy, merge_deals, DayNote, JournalData, JournalDeal, LegacyDump, TradeNote};
use crate::time::DAY;

/// A sync re-reads this much before the last one, for deals the terminal reports late.
pub const OVERLAP_MS: i64 = 3 * DAY;
pub const SAVE_DELAY_MS: i64 = 300;

#[derive(Debug, Default)]
pub struct Journal {
    data: JournalData,
    /// Set when the saved text could not be read: nothing is written over it.
    error: Option<String>,
    dirty: bool,
}

/// The logged-in account, as a sync needs it.
#[derive(Debug, Clone)]
pub struct SyncAccount<'a> {
    pub login: i64,
    pub server: &'a str,
    pub currency: &'a str,
}

impl Journal {
    /// From the saved text; with none, from the earlier journal's dump (which is then saved once).
    pub fn load(saved: Option<&str>, legacy: Option<&str>) -> Journal {
        let loaded = match (saved.filter(|s| !s.is_empty()), legacy) {
            (Some(text), _) => serde_json::from_str::<JournalData>(text).map(|d| (d, false)),
            (None, Some(dump)) => serde_json::from_str::<LegacyDump>(dump).map(|d| (from_legacy(&d), true)),
            (None, None) => Ok((JournalData::default(), false)),
        };
        match loaded {
            Ok((data, dirty)) => Journal { data, error: None, dirty },
            Err(e) => Journal { data: JournalData::default(), error: Some(format!("The journal could not be read: {e}")), dirty: false },
        }
    }

    /// A journal whose file could not be read at all: shown as an error, never written over.
    pub fn failed(error: impl std::fmt::Display) -> Journal {
        Journal { error: Some(format!("The journal could not be read: {error}")), ..Journal::default() }
    }

    /// A write that [`Journal::take_save`] handed out did not reach the disk.
    pub fn save_failed(&mut self) {
        self.dirty = true;
    }

    pub fn is_dirty(&self) -> bool {
        self.dirty && self.error.is_none()
    }

    pub fn data(&self) -> &JournalData {
        &self.data
    }

    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    pub fn update(&mut self, change: impl FnOnce(&mut JournalData)) {
        change(&mut self.data);
        self.dirty = true;
    }

    /// The text to write, once per batch of changes; never any while the saved file is unreadable.
    pub fn take_save(&mut self) -> Option<String> {
        if !self.dirty || self.error.is_some() {
            return None;
        }
        self.dirty = false;
        serde_json::to_string(&self.data).ok()
    }

    /// Changes a trade's note and drops it when nothing is left in it.
    pub fn update_trade(&mut self, key: &str, change: impl FnOnce(&mut TradeNote)) {
        self.update(|d| {
            let note = d.trades.entry(key.to_string()).or_default();
            change(note);
            if note.is_blank() {
                d.trades.remove(key);
            }
        });
    }

    pub fn update_day(&mut self, day: &str, change: impl FnOnce(&mut DayNote)) {
        self.update(|d| {
            let note = d.days.entry(day.to_string()).or_default();
            change(note);
            if note.is_blank() {
                d.days.remove(day);
            }
        });
    }

    /// The `from` of the next `deals` request.
    pub fn sync_from(&self, account: &SyncAccount) -> i64 {
        let known = self.data.accounts.get(&account_key(account.login, account.server));
        known.and_then(|a| a.synced_at).filter(|t| *t != 0).map_or(0, |t| (t - OVERLAP_MS).max(0))
    }

    /// Merges the deals a sync read, started at `started_at`; returns how many are new.
    pub fn sync(&mut self, account: &SyncAccount, deals: &[JournalDeal], started_at: i64) -> usize {
        let key = account_key(account.login, account.server);
        let before = self.data.accounts.get(&key).map_or(0, |a| a.deals.len());
        self.update(|d| {
            let a = d.accounts.entry(key.clone()).or_default();
            a.login = account.login;
            a.server = account.server.into();
            a.currency = account.currency.into();
            a.deals = merge_deals(&a.deals, deals);
            a.synced_at = Some(started_at);
        });
        self.data.accounts[&key].deals.len() - before
    }

    /// The account the journal shows: the connected one, else the one synced last.
    pub fn followed(&self, connected: Option<&str>) -> Option<&str> {
        if let Some((key, _)) = connected.and_then(|c| self.data.accounts.get_key_value(c)) {
            return Some(key);
        }
        self.data.accounts.iter().rev().max_by_key(|(_, a)| a.synced_at.unwrap_or(0)).map(|(k, _)| k.as_str())
    }
}
