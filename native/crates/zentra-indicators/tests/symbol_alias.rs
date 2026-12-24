//! Port of desktop-symbol-alias.test.ts.
use zentra_indicators::symbols::{equivalent_ticker, paired_symbol, prefix, served_symbol};

const LISTED: [&str; 9] = ["USTECc", "US500c", "XAUUSDc", "XAGUSDc", "BTCUSDc", "ETHUSDc", "USDJPYc", "EURUSDc", "EURJPYc"];

#[test]
fn finds_the_same_market_under_another_broker_name_or_suffix() {
    for (from, to) in [("NAS100", Some("USTECc")), ("mt5:SP500.r", Some("US500c")), ("XAUUSD", Some("XAUUSDc")), ("btcusd", Some("BTCUSDc")), ("USDJPY", Some("USDJPYc")), ("GBPUSD", None), ("US30", None)] {
        assert_eq!(equivalent_ticker(from, &LISTED), to, "{from}");
    }
}

#[test]
fn keeps_a_served_symbol_and_maps_an_unserved_one() {
    let resolve = |s: &str| LISTED.contains(&s.trim_start_matches("mt5:")).then(|| s.trim_start_matches("mt5:").to_string());
    let served = |s| served_symbol(s, &LISTED, resolve);
    assert_eq!(served("mt5:XAUUSDc").as_deref(), Some("mt5:XAUUSDc"));
    assert_eq!(served("mt5:NAS100").as_deref(), Some("mt5:USTECc"));
    assert_eq!(served("NAS100").as_deref(), Some("USTECc"));
    assert_eq!(served("mt5:GBPUSD"), None);
}

#[test]
fn maps_a_prefixed_symbol_the_account_no_longer_lists() {
    let listed = ["NAS100", "XAUUSD", "ETHUSD", "BTCUSD", "US30", "EURUSD"];
    let resolve = |s: &str| (prefix(s) == "mt5:").then(|| s[4..].to_string());
    let served = |s| served_symbol(s, &listed, resolve);
    assert_eq!(served("mt5:USTECc").as_deref(), Some("mt5:NAS100"));
    assert_eq!(served("mt5:XAUUSDc").as_deref(), Some("mt5:XAUUSD"));
    assert_eq!(served("mt5:nas100").as_deref(), Some("mt5:nas100"));
    assert_eq!(served("mt5:GBPUSD"), None);
    assert_eq!(served_symbol("mt5:USTECc", &[], resolve).as_deref(), Some("mt5:USTECc"));
}

#[test]
fn pairs_a_renamed_index_with_its_partner() {
    let pair = paired_symbol("USTECc").unwrap();
    assert_eq!(pair, "US500c");
    assert_eq!(equivalent_ticker(&pair, &LISTED), Some("US500c"));
}
