use zentra_journal::cards::*;
use zentra_journal::format::*;
use zentra_journal::pages::*;
use zentra_journal::store::*;
use zentra_journal::time::{self, utc, DAY, HOUR};
use zentra_journal::*;

fn at(date: &str) -> i64 {
    time::parse_iso(date).unwrap()
}

fn noon() -> i64 {
    at("2026-11-26T12:00:00Z")
}

fn deal(ticket: i64, position: i64, kind: &str, entry: &str, time: i64) -> JournalDeal {
    JournalDeal { ticket, position, time, kind: kind.into(), entry: entry.into(), symbol: "NAS100".into(), volume: 1.0, price: 100.0, ..Default::default() }
}

fn journal_with(deals: Vec<JournalDeal>) -> JournalData {
    let mut data = JournalData::default();
    data.accounts.insert("1@S".into(), JournalAccount { login: 1, server: "S".into(), currency: "USD".into(), deals: merge_deals(&[], &deals), ..Default::default() });
    data
}

fn two_trades() -> JournalData {
    let n = noon();
    journal_with(vec![
        JournalDeal { sl: 110.0, commission: -1.0, ..deal(1, 7, "sell", "in", n) },
        JournalDeal { price: 95.0, profit: 50.0, ..deal(2, 7, "buy", "out", n + HOUR) },
        deal(3, 8, "buy", "in", n + 2 * HOUR),
        JournalDeal { price: 98.0, profit: -20.0, swap: -0.5, ..deal(4, 8, "sell", "out", n + 3 * HOUR) },
    ])
}

#[test]
fn builds_one_trade_per_position_with_net_and_r() {
    let trades = account_trades(&two_trades(), "1@S");
    let (later, first) = (&trades[0], &trades[1]);
    assert_eq!((first.key.as_str(), first.direction, first.entry, first.exit), ("1@S#7", Direction::Short, 100.0, 95.0));
    assert_eq!((first.net, first.sl, first.r), (49.0, Some(110.0), Some(0.5)));
    assert_eq!((later.key.as_str(), later.direction, later.net, later.sl, later.r), ("1@S#8", Direction::Long, -20.5, None, None));
}

#[test]
fn leaves_out_open_positions_and_cash_deals() {
    let data = journal_with(vec![
        JournalDeal { volume: 2.0, ..deal(1, 7, "buy", "in", noon()) },
        JournalDeal { profit: 5.0, ..deal(2, 7, "sell", "out", noon()) },
        JournalDeal { profit: 1000.0, ..deal(3, 0, "balance", "in", noon()) },
    ]);
    assert!(account_trades(&data, "1@S").is_empty());
}

#[test]
fn partial_closes_with_swap_and_commission_make_one_trade() {
    let data = journal_with(vec![
        JournalDeal { volume: 0.3, commission: -0.3, ..deal(1, 1, "buy", "in", noon()) },
        JournalDeal { volume: 0.1, price: 110.0, profit: 10.0, commission: -0.1, ..deal(2, 1, "sell", "out", noon() + 1) },
        JournalDeal { volume: 0.2, price: 104.0, profit: 8.0, swap: -1.5, fee: -0.2, ..deal(3, 1, "sell", "out", noon() + 2) },
    ]);
    let trades = account_trades(&data, "1@S");
    assert_eq!(trades.len(), 1);
    assert!((trades[0].net - 15.9).abs() < 1e-9);
    assert!((trades[0].exit - 106.0).abs() < 1e-9);
}

#[test]
fn the_trader_s_stop_wins() {
    let mut data = journal_with(vec![JournalDeal { sl: 90.0, ..deal(1, 1, "buy", "in", noon()) }, JournalDeal { price: 110.0, profit: 10.0, ..deal(2, 1, "sell", "out", noon()) }]);
    data.trades.insert("1@S#1".into(), TradeNote { sl: Some(95.0), ..Default::default() });
    let t = &account_trades(&data, "1@S")[0];
    assert_eq!((t.sl, t.r), (Some(95.0), Some(2.0)));
}

#[test]
fn merges_by_ticket_without_duplicates() {
    let known = [deal(1, 1, "buy", "in", noon()), deal(2, 1, "buy", "in", noon() + HOUR)];
    let new = [JournalDeal { profit: 9.0, ..deal(1, 1, "buy", "in", noon()) }, deal(3, 1, "buy", "in", noon() - HOUR)];
    let merged: Vec<(i64, f64)> = merge_deals(&known, &new).iter().map(|d| (d.ticket, d.profit)).collect();
    assert_eq!(merged, [(3, 0.0), (1, 9.0), (2, 0.0)]);
}

fn four() -> Vec<JournalTrade> {
    let deals = [30.0, -10.0, -20.0, 40.0]
        .iter()
        .enumerate()
        .flat_map(|(i, &profit)| {
            let i = i as i64;
            let t = noon() + i * HOUR;
            [deal(i * 2 + 1, i + 1, "buy", "in", t), JournalDeal { profit, ..deal(i * 2 + 2, i + 1, "sell", "out", t + 1) }]
        })
        .collect();
    account_trades(&journal_with(deals), "1@S")
}

#[test]
fn figures() {
    let s = journal_stats(&four(), utc);
    assert_eq!((s.trades, s.wins, s.losses, s.win_rate, s.net), (4, 2, 2, Some(0.5), 40.0));
    assert_eq!((s.profit_factor, s.avg_win, s.avg_loss, s.expectancy, s.max_drawdown), (Some(70.0 / 30.0), Some(35.0), Some(-15.0), Some(10.0), 30.0));
    assert_eq!((s.streak, s.longest_win_streak, s.longest_loss_streak, s.day_win_rate, s.avg_hold_ms, s.to_review), (1, 1, 2, Some(1.0), Some(1.0), 4));
    assert_eq!(s.best_day, s.worst_day);
    let none = journal_stats(&[], utc);
    assert_eq!((none.trades, none.win_rate, none.profit_factor, none.max_drawdown), (0, None, None, 0.0));
}

#[test]
fn groups_curve_days_and_rules() {
    let trades = four();
    let mut tagged = trades.clone();
    for (i, t) in tagged.iter_mut().enumerate() {
        t.note.tags = Some(if i < 2 { vec!["A+".into(), "London".into()] } else { vec!["London".into()] });
    }
    let row = |key: &str, trades, wins, net| BreakdownRow { key: key.into(), trades, wins, net };
    assert_eq!(breakdown(&tagged, Dimension::Tag, utc), [row("London", 4, 2, 40.0), row("A+", 2, 1, 20.0)]);
    assert_eq!(breakdown(&trades, Dimension::Hold, utc), [row("< 5 min", 4, 2, 40.0)]);
    assert_eq!(breakdown(&trades, Dimension::Direction, utc), [row("Long", 4, 2, 40.0)]);
    assert!(breakdown(&trades, Dimension::Setup, utc).is_empty());
    assert_eq!(equity_curve(&trades).iter().map(|p| p.1).collect::<Vec<_>>(), [30.0, 20.0, 0.0, 40.0]);
    assert_eq!(daily_summary(&trades, utc)[0].1, DaySummary { net: 40.0, trades: 4, wins: 2 });
    let rules = PropRules { start_balance: 2500.0, profit_target: 125.0, max_loss: 250.0, daily_loss: 125.0, ..Default::default() };
    let p = rule_progress(&rules, &trades, noon(), utc);
    assert_eq!(p, RuleProgress { profit: 40.0, target: 40.0 / 125.0, max_loss: 0.0, daily_loss: 0.0, today_net: 40.0, today_trades: 4 });
    let losing: Vec<_> = trades.iter().filter(|t| t.net < 0.0).cloned().collect();
    let p = rule_progress(&rules, &losing, noon(), utc);
    assert_eq!((p.target, p.max_loss, p.daily_loss), (0.0, 30.0 / 250.0, 30.0 / 125.0));
}

const DUMP: &str = r#"{
 "accounts":[{"id":"a1","name":"MT5 26969858 · FivePercentOnline-Real","alias":"The5er","currency":"USD"},{"id":"a2","name":"Manual","alias":null,"currency":"USD"}],
 "executions":[
  {"id":"x1","account_id":"a1","symbol":"NAS100","side":"sell","quantity":0.68,"price":26154.42,"fee":0.5,"executed_at":"2026-11-26T08:06:50.636Z","import_metadata_json":"{\"id\":\"447265491\",\"group\":\"mt5:637138320\"}"},
  {"id":"x2","account_id":"a1","symbol":"NAS100","side":"buy","quantity":0.68,"price":26147.39,"fee":0,"executed_at":"2026-11-26T08:34:11.127Z","import_metadata_json":"{\"id\":\"447277409\",\"group\":\"mt5:637138320\",\"reportedGrossPnl\":4.78}"}],
 "trades":[{"key":"old","account_id":"a1","execution_ids_json":"[\"x1\",\"x2\"]","notes":"Waited for the sweep","tags_json":"[\"A+\"]","stop_loss":26190.98,"profit_target":null}],
 "days":[{"date":"2026-12-10","note":""}],
 "settings":[{"key":"accountRules","value":"{\"a1\":{\"startBalance\":2500,\"profitTarget\":125,\"maxLoss\":250,\"dailyLoss\":125,\"plan\":\"High Stakes\"}}"}],
 "shots":[{"ownerType":"day","ownerId":"2026-12-10","name":"plan|bearish|Daily|image.png","file":"f1.png"},{"ownerType":"trade","ownerId":"old","name":"entry.png","file":"f2.png"}]}"#;

#[test]
fn imports_the_earlier_journal() {
    let mut j = Journal::load(None, Some(DUMP));
    assert_eq!(j.error(), None);
    let key = "26969858@FivePercentOnline-Real";
    assert_eq!(j.data().accounts.keys().collect::<Vec<_>>(), [key]);
    let a = &j.data().accounts[key];
    assert_eq!(a.alias.as_deref(), Some("The5er"));
    let r = a.rules.as_ref().unwrap();
    assert_eq!((r.start_balance, r.profit_target, r.max_loss, r.daily_loss), (2500.0, 125.0, 250.0, 125.0));
    let t = &account_trades(j.data(), key)[0];
    assert_eq!((t.position, t.direction, t.sl), (637138320, Direction::Short, Some(26190.98)));
    assert_eq!(t.note.notes.as_deref(), Some("Waited for the sweep"));
    assert_eq!(t.note.shots.as_ref().unwrap()[0].name, "entry.png");
    assert!((t.net - 4.28).abs() < 1e-6);
    let day = &j.data().days["2026-12-10"];
    assert_eq!((day.note.as_deref(), day.shots.as_ref().unwrap()[0].name.as_str()), (None, "image.png"));
    // Saved once after the import.
    assert!(j.take_save().is_some());
    assert!(j.take_save().is_none());
}

#[test]
fn loads_and_saves_without_loss() {
    let text = r#"{"version":1,"later":[1],"accounts":{"1@S":{"login":1,"server":"S","currency":"USD","x":true,"syncedAt":5,"rules":{"startBalance":1.5,"profitTarget":0.0,"maxLoss":0.0,"dailyLoss":0.0,"y":2},
      "deals":[{"ticket":1,"position":2,"time":3,"type":"buy","entry":"in","symbol":"E","volume":0.1,"price":1.1,"sl":0.0,"tp":0.0,"commission":0.0,"swap":0.0,"fee":0.0,"profit":0.0,"magic":7}]}},
      "trades":{"1@S#2":{"tags":[],"reviewed":false,"z":"q"}},"days":{"2026-01-01":{"plan":"p","mood":3}}}"#;
    let mut j = Journal::load(Some(text), None);
    j.update(|_| {});
    let saved: serde_json::Value = serde_json::from_str(&j.take_save().unwrap()).unwrap();
    assert_eq!(saved, serde_json::from_str::<serde_json::Value>(text).unwrap());
}

#[test]
fn a_damaged_file_is_never_written_over() {
    for bad in ["{", "null", r#"{"version":1,"accounts":[],"trades":{},"days":{}}"#] {
        let mut j = Journal::load(Some(bad), Some(DUMP));
        assert!(j.error().is_some(), "{bad}");
        j.update_day("2026-01-01", |d| d.plan = Some("x".into()));
        assert_eq!(j.take_save(), None);
    }
}

#[test]
fn syncs_with_overlap_and_drops_blank_notes() {
    let mut j = Journal::load(None, None);
    let who = SyncAccount { login: 1, server: "S", currency: "USD" };
    assert_eq!(j.sync_from(&who), 0);
    assert_eq!(j.sync(&who, &[deal(1, 1, "buy", "in", 1)], 10 * DAY), 1);
    assert_eq!(j.sync_from(&who), 7 * DAY);
    assert_eq!(j.sync(&who, &[deal(1, 1, "buy", "in", 1)], 11 * DAY), 0);
    assert_eq!(j.followed(Some("9@other")), Some("1@S"));
    j.update_trade("1@S#1", |n| n.rating = Some(4.0));
    j.update_trade("1@S#1", |n| n.rating = None);
    assert!(j.data().trades.is_empty());
}

fn trade_on(date: &str, net: f64, idx: i64) -> JournalTrade {
    let t = at(&format!("{date}T12:00:00")) + idx * 60_000;
    JournalTrade { closed_at: t, opened_at: t - HOUR, net, ..Default::default() }
}

#[test]
fn activity_calendar() {
    let end = at("2026-12-14T15:00:00");
    let m = build_activity(&[], end, 53, utc);
    assert_eq!((m.weeks, m.active_days, m.streak, m.best_streak, m.cells.len()), (53, 0, 0, 0, 365));
    assert_eq!((m.cells[0].row, m.cells[0].col), (0, 0));
    let last = m.cells.last().unwrap();
    assert_eq!((last.day.as_str(), last.col, last.row), ("2026-12-14", 52, 0));
    assert!(m.months.len() >= 12);

    let mut trades = vec![trade_on("2026-10-12", 50.0, 0), trade_on("2026-10-13", 50.0, 0), trade_on("2026-10-13", 50.0, 1)];
    trades.extend((0..4).map(|i| trade_on("2026-10-14", 25.0, i)));
    trades.extend((0..8).map(|i| trade_on("2026-10-15", 10.0, i)));
    trades.extend([trade_on("2026-12-13", -20.0, 0), trade_on("2026-12-14", 80.0, 0), trade_on("2024-01-05", 100.0, 0)]);
    let m = build_activity(&trades, end, 53, utc);
    assert_eq!((m.active_days, m.best_streak, m.streak), (6, 4, 2));
    let cell = |d: &str| m.cells.iter().find(|c| c.day == d).unwrap();
    assert_eq!(["2026-10-11", "2026-10-12", "2026-10-13", "2026-10-14", "2026-10-15"].map(|d| cell(d).level), [0, 1, 1, 2, 4]);
    assert_eq!((cell("2026-10-15").trades, cell("2026-12-14").net), (8, 80.0));

    let trades = ["2026-12-11", "2026-12-12", "2026-12-13"].map(|d| trade_on(d, 100.0, 0));
    let m = build_activity(&trades, end, 53, utc);
    assert_eq!((m.active_days, m.best_streak, m.streak), (3, 3, 0));
}

#[test]
fn local_day_follows_the_zone() {
    let late = at("2026-11-26T23:00:00Z");
    assert_eq!(day_key(late, utc), "2026-11-26");
    assert_eq!(day_key(late, |_| 7 * HOUR), "2026-11-27");
    assert_eq!(at("2026-11-26T12:00:00+07:00"), at("2026-11-26T05:00:00Z"));
}

#[test]
fn overview_and_report_figures() {
    let now = at("2026-11-26T15:00:00");
    let trade = |net: f64, ago: i64| JournalTrade { closed_at: now - ago, opened_at: now - ago - 600_000, net, ..Default::default() };
    let trades = [trade(30.0, HOUR), trade(-10.0, DAY), trade(-20.0, 2 * DAY)];
    let s = journal_stats(&trades, utc);
    assert_eq!((ratio(s.profit_factor), duration(s.avg_hold_ms)), ("1.00".into(), "10 min".into()));
    assert_eq!(ratio(journal_stats(&[trade(30.0, HOUR)], utc).profit_factor), "—");
    let text = |b: &DayBar| format!("{}{}", b.value.clone().unwrap_or_default(), b.date.clone().unwrap_or_default());
    let few: Vec<_> = day_bars(&[trade(30.0, HOUR), trade(-10.0, DAY)], utc).iter().map(text).collect();
    assert_eq!(few, ["−10.0025 Nov", "+30.0026 Nov"]);
    let many: Vec<_> = (0..40).map(|i| trade(5.0, HOUR + i * DAY)).collect();
    let bars = day_bars(&many, utc);
    assert_eq!(bars.len(), 30);
    assert!(bars.iter().all(|b| b.value.is_none()));
    // Thursday won 30, Wednesday lost 60.
    let rows = breakdown(&[trade(30.0, HOUR), trade(-60.0, DAY)], Dimension::Weekday, utc);
    assert_eq!(group_bars(&rows), [(0.0, 50.0), (50.0, 25.0)]);
    let filter = TradeFilter { wins: Some(false), query: " lon ".into(), ..Default::default() };
    let mut t = trade(-1.0, 0);
    assert!(!filter.matches(&t));
    t.note.tags = clean_list("London, London, ,A+");
    assert_eq!(t.note.tags.as_ref().unwrap().len(), 2);
    assert!(filter.matches(&t));
    let month = calendar_month(&JournalData::default(), &trades, "2026-11", utc);
    assert_eq!((month.green_days, month.trading_days, month.weeks.len()), (1, 3, 1));
    assert_eq!(shift_month("2026-01", -1).unwrap(), "2025-12");
    assert_eq!(money(5028.5), "5,028.50");
    assert_eq!(price(Some(26154.4)), "26,154.4");
}

#[test]
fn cards() {
    let trades = account_trades(&two_trades(), "1@S");
    let summary = |account, trades, floating, positions| {
        summary_card(&SummaryInput { account, currency: "USD", trades, balance: 5028.5, equity: 5040.0, floating, positions, now: noon() }, utc)
    };
    let card = summary("The5er · 1", &trades, 11.5, 1);
    assert_eq!((card.width, card.height), (960, 450));
    for part in ["+28<tspan opacity=\"0.55\">.50</tspan>", "2 trades (1W / 1L) · +14.25 per trade", "<path d=\"M", ">The5er · 1<", ">2 closed<", ">5,028.50<", ">1 position<"] {
        assert!(card.svg.contains(part), "{part}");
    }
    let dip = journal_with(vec![
        deal(1, 8, "buy", "in", noon()),
        JournalDeal { price: 98.0, profit: -20.0, ..deal(2, 8, "sell", "out", noon() + HOUR) },
        deal(3, 7, "buy", "in", noon() + 2 * HOUR),
        JournalDeal { price: 105.0, profit: 50.0, ..deal(4, 7, "sell", "out", noon() + 3 * HOUR) },
    ]);
    let svg = summary("A", &account_trades(&dip, "1@S"), 0.0, 0).svg;
    let strokes: Vec<&str> = svg.match_indices("fill=\"none\" stroke=\"").map(|(i, m)| &svg[i + m.len()..i + m.len() + 7]).collect();
    assert_eq!(strokes, ["#089981", "#f23645"]);
    let svg = stats_card("The5er · 1", &trades, utc).svg;
    for part in [">50.0%<", ">1 wins · 1 losses<", ">The5er · 1 · 2 trades<"] {
        assert!(svg.contains(part), "{part}");
    }
    assert!(list_card("Open positions", "", &[], "No open positions.").svg.contains(">No open positions.<"));
    let card = list_card("Recent trades", "A&B", &trade_rows(&trades, 8, utc), "");
    for part in [">A&amp;B<", ">NAS100 · short<", ">+49.00<", ">−20.50<"] {
        assert!(card.svg.contains(part), "{part}");
    }
    assert_eq!(card.height, 92 + 2 * 62 + 50);
    let card = calendar_card("The5er · 1", "2026-11", &trades, utc).unwrap();
    assert_eq!(card.height, 136 + 6 * 86 + 56);
    assert!(card.svg.contains("November 2026 · +28.50 · 1 trading day"));
    assert!(card.svg.contains(">2 trades<"));
}

#[test]
fn an_unread_or_unsaved_journal_behaves() {
    let mut broken = zentra_journal::store::Journal::failed("cannot open");
    broken.update(|d| d.accounts.clear());
    assert!(broken.error().unwrap().ends_with("cannot open"));
    assert!(broken.take_save().is_none() && !broken.is_dirty());

    let mut kept = zentra_journal::store::Journal::load(None, None);
    kept.update_day("2026-01-01", |n| n.plan = Some("wait".into()));
    assert!(kept.take_save().is_some());
    kept.save_failed();
    assert!(kept.is_dirty() && kept.take_save().is_some(), "a failed write is tried again");
}
