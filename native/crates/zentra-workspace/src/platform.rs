//! The platform the whole app runs on. Saved files hold only the ids.

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Platform {
    /// MetaTrader 5.
    Forex,
    Futures,
    Crypto,
}

impl Platform {
    /// In the order they are shown.
    pub const ALL: [Platform; 3] = [Platform::Forex, Platform::Futures, Platform::Crypto];

    pub fn id(self) -> &'static str {
        match self {
            Platform::Forex => "forex",
            Platform::Futures => "futures",
            Platform::Crypto => "crypto",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|p| p.id() == id.trim())
    }

    /// Whether orders may be sent.
    pub fn trades(self) -> bool {
        self == Platform::Forex
    }

    /// Whether it can be opened: Futures has no data source yet.
    pub fn available(self) -> bool {
        self != Platform::Futures
    }

    /// The chart of a first visit.
    pub fn default_symbol(self) -> &'static str {
        match self {
            Platform::Forex => "EURUSD",
            Platform::Futures => "MES",
            Platform::Crypto => "BTCUSDT",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_come_back_and_unknown_ones_do_not() {
        for p in Platform::ALL {
            assert_eq!(Platform::from_id(p.id()), Some(p));
        }
        assert_eq!(Platform::from_id("crypto\n"), Some(Platform::Crypto));
        assert_eq!(Platform::from_id("Forex"), None);
        assert_eq!(Platform::ALL.map(Platform::trades), [true, false, false]);
        assert_eq!(Platform::ALL.map(Platform::available), [true, false, true]);
        assert_eq!(Platform::ALL.map(Platform::default_symbol), ["EURUSD", "MES", "BTCUSDT"]);
    }
}
