//! What a finished backtest shows: performance, trades, simulation, comparison and the
//! out-of-sample check. Views over data the backtest panel owns; nothing here runs a script.

#[path = "backtest_charts.rs"]
pub mod charts;
#[path = "backtest_mc.rs"]
pub mod mc;

use std::collections::HashSet;
use std::hash::Hash;
use std::sync::{Arc, Mutex};

use iced::widget::{Column, Row as Line, Space, button, column, container, keyed_column, responsive, rich_text, row, rule, scrollable, span, text::{self}};
use iced::{Alignment, Color, Element, Length};
use zentra_algo::compare::{Point as Sample, curve_drawdown, exit_mix, split_trades, sum_curves};
use zentra_algo::oos::{self, Cut, OverfitRules, Spans, SplitSummary};
use zentra_algo::pool::RunDetail;
use zentra_algo::properties::{CommissionType, Sizing, StrategyProps};
use zentra_algo::report::TradeDetailRow;
use zentra_algo::sweep::{RunFigures, Split, SweepAxis, combination_at};
use zentra_chart::{ChartPalette, with_alpha};
use zentra_algo::reconcile::Direction;
use zentra_journal::format as fmt;
use zentra_journal::pages::{Activity, build_activity};
use zentra_journal::time::{self, Zone};

use crate::icons::controls;
use crate::i18n::msg;

/// Text with the page's line height.
fn text<'a>(content: impl text::IntoFragment<'a>) -> iced::widget::Text<'a> {
    iced::widget::text(content).line_height(1.4)
}

/// From this width the views use the full layout, below it the docked one.
pub const FULL: f32 = 640.0;
const CALENDAR_MIN: f32 = 640.0;

/// One finished run.
#[derive(Debug, Clone)]
pub struct Shown {
    /// Unique per run: caches and simulations are kept for it.
    pub id: u64,
    #[allow(dead_code)] // tells the runs apart in logs and tests
    pub name: String,
    pub symbol: String,
    pub timeframe: String,
    #[allow(dead_code)] // the other end of the tested range
    pub from: i64,
    pub to: i64,
    pub digits: u32,
    pub props: StrategyProps,
    pub detail: Arc<RunDetail>,
}

/// One strategy of the comparison with its best run on every market.
#[derive(Debug, Clone)]
pub struct CompareEntry {
    pub id: String,
    pub name: String,
    /// Colour slot, 0 to 5.
    pub slot: usize,
    pub markets: Vec<Shown>,
}

#[derive(Debug, Clone)]
pub struct OosMarket {
    pub label: String,
    /// `SPLIT_STRIDE` numbers per combination.
    pub stats: Arc<Vec<f64>>,
    pub axes: Vec<SweepAxis>,
}

#[derive(Debug, Clone)]
pub struct OosData {
    pub markets: Vec<OosMarket>,
    pub split: i64,
    pub spans: Spans,
    pub capital: f64,
    pub rules: OverfitRules,
    /// In-sample and out-of-sample net of the top run, in percent of the capital.
    pub best: Option<(f64, f64)>,
    /// The same with its out-of-sample profit factor, of the top run that holds up.
    pub best_holding: Option<(f64, f64, Option<f64>)>,
    pub hide_overfit: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
pub enum Col {
    #[default]
    Num,
    Opened,
    Net,
    Mfe,
    Mae,
    Total,
}

/// Input of these views.
#[derive(Debug, Clone)]
pub enum ResultMsg {
    Mc(mc::McMsg),
    /// 0 all, 1 long, 2 short.
    TradeSide(u8),
    /// 0 all, 1 winners, 2 losers.
    TradeResult(u8),
    Sort(Col),
    Detailed(bool),
    Scrolled(u64, f32),
    Show(i64, i64),
    CalendarCounts(bool),
    CompareDrawdown(bool),
    /// 0 net, 1 profit factor, 2 drawdown.
    Heat(u8),
    Focus(String),
    /// A rule field's text, with the rules it edits.
    Rule(usize, String, OverfitRules),
    CutPeaks(OverfitRules),
    HideOverfit(bool),
}

/// What an input asks of the panel.
#[derive(Debug, Clone)]
#[allow(dead_code)]
pub enum ResultOut {
    /// Show this trade on the chart: opened, closed (milliseconds).
    ShowTrade(i64, i64),
    Rules(OverfitRules),
    HideOverfit(bool),
    /// Open this strategy's own report.
    Focus(String),
}

type Memo<K, T> = Mutex<Option<(K, Arc<T>)>>;

/// What `make` gives for `key`, made again only when the key changes.
fn memo<K: PartialEq, T>(slot: &Memo<K, T>, key: K, make: impl FnOnce() -> T) -> Arc<T> {
    let mut slot = slot.lock().unwrap_or_else(|e| e.into_inner());
    match slot.as_ref() {
        Some((k, v)) if *k == key => v.clone(),
        _ => {
            let value = Arc::new(make());
            *slot = Some((key, value.clone()));
            value
        }
    }
}

type TradeKey = (u64, Col, bool, u8, u8);

/// What these views remember: sorting, filters, simulation settings, caches.
pub struct ResultsUi {
    /// The time zone dates are written in.
    pub zone: Zone,
    pub mc: mc::McState,
    side: u8,
    result: u8,
    sort: Col,
    pub(crate) ascending: bool,
    detailed: bool,
    /// Run and offset of the trade list.
    scrolled: (u64, f32),
    /// A new list, scrolled to its top, after a sort or filter change.
    list_gen: u32,
    calendar_counts: bool,
    compare_drawdown: bool,
    heat: u8,
    /// The rule field being typed in.
    rule_text: Option<(usize, String)>,
    order: Memo<TradeKey, Vec<u32>>,
    activity: Memo<u64, Activity>,
    compared: Memo<u64, Vec<Summary>>,
    split: Memo<u64, OosFacts>,
}

impl Default for ResultsUi {
    fn default() -> Self {
        Self {
            zone: zentra_backend::local_time::offset_ms,
            mc: Default::default(),
            side: 0,
            result: 0,
            sort: Col::Num,
            ascending: false,
            detailed: false,
            scrolled: (0, 0.0),
            list_gen: 0,
            calendar_counts: false,
            compare_drawdown: false,
            heat: 0,
            rule_text: None,
            order: Default::default(),
            activity: Default::default(),
            compared: Default::default(),
            split: Default::default(),
        }
    }
}

/// The trades that pass the filters, in the list's order.
pub fn trade_order(trades: &[TradeDetailRow], side: u8, result: u8, sort: Col, ascending: bool) -> Vec<u32> {
    let mut out: Vec<u32> = (0..trades.len() as u32)
        .filter(|&i| {
            let t = &trades[i as usize];
            (side == 0 || (side == 1) == (t.side == Direction::Long)) && (result != 1 || t.net > 0.0) && (result != 2 || t.net < 0.0)
        })
        .collect();
    let value = |t: &TradeDetailRow| match sort {
        Col::Num => t.num as f64,
        Col::Opened => t.opened_at as f64,
        Col::Net => t.net,
        Col::Mfe => t.mfe,
        Col::Mae => t.mae,
        Col::Total => t.cum_net,
    };
    // The list comes in trade order.
    if sort != Col::Num {
        out.sort_by(|&a, &b| value(&trades[a as usize]).total_cmp(&value(&trades[b as usize])));
    }
    if !ascending {
        out.reverse();
    }
    out
}

impl ResultsUi {
    pub fn update(&mut self, m: ResultMsg) -> Option<ResultOut> {
        match m {
            ResultMsg::Mc(m) => self.mc.update(m),
            ResultMsg::TradeSide(v) => {
                self.side = v;
                self.rewind_list();
            }
            ResultMsg::TradeResult(v) => {
                self.result = v;
                self.rewind_list();
            }
            ResultMsg::Sort(col) => {
                self.rewind_list();
                self.ascending = self.sort == col && !self.ascending;
                self.sort = col;
            }
            ResultMsg::Detailed(on) => self.detailed = on,
            ResultMsg::Scrolled(id, y) => self.scrolled = (id, y),
            ResultMsg::Show(opened, closed) => return Some(ResultOut::ShowTrade(opened, closed)),
            ResultMsg::CalendarCounts(on) => self.calendar_counts = on,
            ResultMsg::CompareDrawdown(on) => self.compare_drawdown = on,
            ResultMsg::Heat(v) => self.heat = v,
            ResultMsg::Focus(id) => return Some(ResultOut::Focus(id)),
            ResultMsg::Rule(field, typed, rules) => {
                let next = with_rule(rules, field, &typed);
                self.rule_text = Some((field, typed));
                return next.map(ResultOut::Rules);
            }
            ResultMsg::CutPeaks(rules) => return Some(ResultOut::Rules(rules)),
            ResultMsg::HideOverfit(on) => return Some(ResultOut::HideOverfit(on)),
        }
        None
    }

    fn rewind_list(&mut self) {
        self.scrolled = (0, 0.0);
        self.list_gen = self.list_gen.wrapping_add(1);
    }

    /// Work for a blocking thread; its message goes back to `update`.
    pub fn take_job(&mut self) -> Option<Box<dyn FnOnce() -> ResultMsg + Send>> {
        self.mc.take_job()
    }

    pub fn animating(&self) -> bool {
        self.mc.animating()
    }

    pub fn tick(&self) -> ResultMsg {
        ResultMsg::Mc(mc::McMsg::Tick)
    }

    pub fn performance<'a>(&'a self, run: &'a Shown, width: f32, p: ChartPalette) -> Element<'a, ResultMsg> {
        responsive(move |size| self.performance_page(run, width, size.height, p)).into()
    }

    pub fn trades<'a>(&'a self, run: &'a Shown, width: f32, height: f32, p: ChartPalette) -> Element<'a, ResultMsg> {
        let wide = width >= FULL;
        let a = &run.detail.report.analytics;
        let all = a.trades_analysis.all;
        let hist = column![
            head(msg("bt.res.distribution", "P&L Distribution (USD)"), p),
            charts::plot(charts::Histogram { id: run.id, bins: &a.pnl_bins, markers: &a.pnl_markers, p }, 185.0),
            legend(
                vec![
                    (msg("bt.res.avg_winning", "Avg Winning Trade"), p.up_text),
                    (msg("bt.res.avg_losing", "Avg Losing Trade"), p.down_text),
                    (msg("bt.res.avg_trade", "Avg Trade"), p.bright),
                ],
                p,
            ),
        ];
        let mut counts = vec![(msg("bt.res.winners_count", "{n} winners"), all.wins, p.up_text), (msg("bt.res.losers_count", "{n} losers"), all.losses, p.down_text)];
        if all.breakeven > 0 {
            counts.push((msg("bt.res.breakeven_count", "{n} breakeven"), all.breakeven, p.text_muted));
        }
        let counts = counts.into_iter().map(|(label, n, color)| {
            let dot = container(Space::new()).width(8).height(8).style(move |_| filled(color, 4.0));
            let words = column![
                iced::widget::text(n).size(12).line_height(1.2).font(controls::semibold()).color(p.bright),
                text(label.replace("{n}", "").trim().to_string()).size(11).color(p.text_muted)
            ];
            row![container(dot).padding(iced::padding::top(4)), words].spacing(7)
        });
        let donut = column![
            head(msg("bt.res.win_rate", "Win Rate"), p),
            container(row![
                container(charts::plot(charts::Donut { wins: all.wins, losses: all.losses, breakeven: all.breakeven, p }, 150.0)).width(150),
                counts.fold(Column::new().spacing(10), |c, line| c.push(line)),
            ]
            .spacing(24)
            .align_y(Alignment::Center))
            .center_x(Length::Fill)
            .center_y(185),
        ];

        let sides = a.trades_analysis;
        let sides = [sides.all, sides.long, sides.short];
        let money = |v: Option<f64>| v.map_or("—".to_string(), usd);
        let count = |name, f: fn(&zentra_algo::report::TradeSide) -> usize| Row::plain(name, sides.map(|s| f(&s).to_string()), p);
        let amount = |name, f: fn(&zentra_algo::report::TradeSide) -> Option<f64>| Row::plain(name, sides.map(|s| money(f(&s))), p);
        let mut avg = amount(msg("bt.res.avg_pnl", "Avg P&L"), |s| s.avg_pnl);
        avg.colors = sides.map(|s| s.avg_pnl.map_or(p.bright, |v| tone(v, p)));
        let analysis = table(
            [msg("bt.res.trade_metric", "Trade Metric"), msg("bt.res.all", "All"), msg("bt.res.long", "Long"), msg("bt.res.short", "Short")],
            vec![
                count(msg("bt.res.closed", "Closed Trades"), |s| s.closed),
                count(msg("bt.res.winning", "Winning Trades"), |s| s.wins),
                count(msg("bt.res.losing", "Losing Trades"), |s| s.losses),
                count(msg("bt.res.breakeven_row", "Breakeven Trades"), |s| s.breakeven),
                Row::plain(msg("bt.res.win_rate", "Win Rate"), sides.map(|s| fmt::pct(s.win_rate)), p),
                avg,
                amount(msg("bt.res.avg_winning", "Avg Winning Trade"), |s| s.avg_win),
                amount(msg("bt.res.avg_losing", "Avg Losing Trade"), |s| s.avg_loss),
                amount(msg("bt.res.largest_win", "Largest Winning Trade"), |s| s.largest_win),
                amount(msg("bt.res.largest_loss", "Largest Losing Trade"), |s| s.largest_loss),
            ],
            p,
        );
        let d = a.duration;
        let d = [d.all, d.long, d.short];
        let decimal = |v: f64| format!("{}", (v * 100.0).round() / 100.0);
        let row_of = |name, f: &dyn Fn(&zentra_algo::report::DurationSide) -> String| Row::plain(name, d.map(|s| f(&s)), p);
        let durations = table(
            [msg("bt.res.duration_frequency", "Duration & Frequency"), msg("bt.res.all", "All"), msg("bt.res.long", "Long"), msg("bt.res.short", "Short")],
            vec![
                row_of(msg("bt.res.avg_bars", "Avg Trade Duration (bars)"), &|s| decimal(s.avg_duration_bars)),
                row_of(msg("bt.res.avg_win_bars", "Avg Winning Trade Duration (bars)"), &|s| decimal(s.avg_win_duration_bars)),
                row_of(msg("bt.res.avg_loss_bars", "Avg Losing Trade Duration (bars)"), &|s| decimal(s.avg_loss_duration_bars)),
                row_of(msg("bt.res.per_day", "Avg Trades per Day"), &|s| decimal(s.avg_trades_per_day)),
                row_of(msg("bt.res.per_week", "Avg Trades per Week"), &|s| decimal(s.avg_trades_per_week)),
                row_of(msg("bt.res.longest_bars", "Longest Trade (bars)"), &|s| s.longest_trade_bars.to_string()),
                row_of(msg("bt.res.shortest_bars", "Shortest Trade (bars)"), &|s| s.shortest_trade_bars.to_string()),
                row_of(msg("bt.res.win_streak_bars", "Longest Winning Streak (bars)"), &|s| s.longest_win_streak_bars.to_string()),
                row_of(msg("bt.res.loss_streak_bars", "Longest Losing Streak (bars)"), &|s| s.longest_loss_streak_bars.to_string()),
            ],
            p,
        );
        let scatter = column![
            head(msg("bt.res.duration_pnl", "Duration vs P&L (USD)"), p),
            charts::plot(charts::Scatter { id: run.id, trades: &a.trade_details, p }, 210.0),
            legend(vec![(msg("bt.res.profit", "Profit"), p.up_text), (msg("bt.res.loss", "Loss"), p.down_text), (msg("bt.res.trendline", "Trendline"), p.text_muted)], p),
            durations,
        ]
        .spacing(10);
        page(column![self.trade_list(run, width, height, p), card(halves(hist.into(), donut.into(), wide), wide, p), card(analysis, wide, p), card(scatter, wide, p)], p)
    }

    pub fn simulation<'a>(&'a self, run: &'a Shown, width: f32, p: ChartPalette) -> Element<'a, ResultMsg> {
        self.simulation_page(run, width, p)
    }

    pub fn compare<'a>(&'a self, entries: &'a [CompareEntry], oos: Option<&'a OosData>, width: f32, p: ChartPalette) -> Element<'a, ResultMsg> {
        self.compare_page(entries, oos, width, p)
    }

    // ---- performance ----

    pub(crate) fn performance_page<'a>(&'a self, run: &'a Shown, width: f32, height: f32, p: ChartPalette) -> Element<'a, ResultMsg> {
        let wide = width >= FULL;
        let report = &run.detail.report;
        let a = &report.analytics;
        let curve = container(charts::plot(
            charts::Equity { id: run.id, equity: &report.equity, drawdown: &report.drawdown, zone: self.zone, p },
            Length::Fill,
        ))
        .padding(iced::Padding { top: 14.0, right: 0.0, bottom: 6.0, left: if wide { 10.0 } else { 4.0 } });
        let side = side_figures(run, p);
        let first: Element<'a, ResultMsg> = if wide {
            let list = side.into_iter().fold(Column::new(), |c, (name, value, color)| {
                c.push(row![text(name).size(13).color(p.text_muted), iced::widget::space::horizontal(), text(value).size(13).font(controls::medium()).color(color)].padding([6, 0]))
            });
            row![curve.width(Length::Fill).height(Length::Fill), rule::vertical(1).style(line_style(p)), container(list).width(248).padding([14, 18])]
                .height((height - 74.0).max(440.0))
                .into()
        } else {
            let mut cells = side.into_iter().map(|(name, value, color)| {
                row![text(name).size(13).color(p.text_muted), iced::widget::space::horizontal(), text(value).size(13).font(controls::medium()).color(color)].padding([6, 0]).width(Length::Fill)
            });
            let mut list = Column::new();
            while let Some(one) = cells.next() {
                let mut pair = row![one].spacing(24);
                if let Some(two) = cells.next() {
                    pair = pair.push(two);
                }
                list = list.push(pair);
            }
            column![curve.height(300), rule::horizontal(1).style(line_style(p)), container(list).padding([8, 14])].into()
        };

        let [all, long, short] = [a.performance.all, a.performance.long, a.performance.short];
        let sides = [all, long, short];
        let amount = |name, f: fn(&zentra_algo::report::PerfSide) -> f64| Row::plain(name, sides.map(|s| usd(f(&s))), p);
        let toned = |name, f: fn(&zentra_algo::report::PerfSide) -> f64, signed: bool| Row {
            name,
            cells: sides.map(|s| if signed { fmt::signed(f(&s)) } else { usd(f(&s)) }),
            colors: sides.map(|s| tone(f(&s), p)),
            sub: false,
        };
        let only_all = |name, value: String, color: Color| Row { name, cells: [value, "—".into(), "—".into()], colors: [color, p.bright, p.bright], sub: false };
        let metrics = table(
            [msg("bt.res.metric", "Metric"), msg("bt.res.all", "All"), msg("bt.res.long", "Long"), msg("bt.res.short", "Short")],
            vec![
                toned(msg("bt.res.net_profit", "Net Profit"), |s| s.net_profit, true),
                Row::plain("CAGR", sides.map(|s| cagr(s.cagr)), p),
                amount(msg("bt.res.gross_profit", "Gross Profit"), |s| s.gross_profit),
                amount(msg("bt.res.gross_loss", "Gross Loss"), |s| s.gross_loss),
                Row {
                    name: msg("bt.res.profit_factor", "Profit Factor"),
                    cells: sides.map(|s| number(s.profit_factor, 3)),
                    colors: sides.map(|s| s.profit_factor.map_or(p.bright, |v| if v >= 1.0 { p.up_text } else { p.down_text })),
                    sub: false,
                },
                toned(msg("bt.res.pnl_day", "Average P&L per Day"), |s| s.avg_pnl_per_day, false),
                toned(msg("bt.res.pnl_week", "Average P&L per Week"), |s| s.avg_pnl_per_week, false),
                only_all(msg("bt.res.drawdown", "Drawdown"), format!("{} ({:.2}%)", usd(all.max_drawdown), all.max_drawdown_pct * 100.0), p.bright),
                Row { name: msg("bt.res.risk_adjusted", "Risk-Adjusted Performance"), cells: Default::default(), colors: [p.bright; 3], sub: true },
                only_all(msg("bt.res.calmar", "Calmar Ratio"), number(Some(all.calmar), 3), tone(all.calmar, p)),
                only_all(msg("bt.res.sharpe", "Sharpe Ratio"), number(Some(all.sharpe), 3), tone(all.sharpe, p)),
                only_all(msg("bt.res.sortino", "Sortino Ratio"), number(Some(all.sortino), 3), tone(all.sortino, p)),
            ],
            p,
        );

        let bars = |title: &'static str, kind: u8, items: Vec<charts::Bar>| {
            column![
                head(title, p),
                charts::plot(charts::Bars { key: charts::key((kind, run.id), p), items, p }, 175.0),
                legend(vec![(msg("bt.res.profit", "Profit"), p.up_text), (msg("bt.res.loss", "Loss"), p.down_text)], p),
            ]
        };
        let weekdays = [
            msg("bt.res.sun", "Sun"),
            msg("bt.res.mon", "Mon"),
            msg("bt.res.tue", "Tue"),
            msg("bt.res.wed", "Wed"),
            msg("bt.res.thu", "Thu"),
            msg("bt.res.fri", "Fri"),
            msg("bt.res.sat", "Sat"),
        ];
        let daily = bars(
            msg("bt.res.by_day", "Net by day (USD)"),
            20,
            a.daily_pnl.iter().map(|d| charts::Bar { label: d.label.clone(), value: d.net, trades: d.trades }).collect(),
        );
        let weekly = bars(
            msg("bt.res.by_weekday", "Net by weekday (USD)"),
            21,
            a.weekday_pnl.iter().map(|d| charts::Bar { label: weekdays.get(d.day_index).copied().unwrap_or(d.label).to_string(), value: d.net, trades: d.trades }).collect(),
        );

        let size = if run.props.sizing == Sizing::Lots {
            msg("bt.res.lots", "{n} lots")
        } else if run.props.sizing == Sizing::Equity {
            msg("bt.res.pct_equity", "{n}% of equity")
        } else {
            msg("bt.res.pct_risk", "{n}% risk")
        };
        let props = &run.props;
        let commission = match props.commission_type {
            _ if props.commission == 0.0 => msg("bt.res.none", "None").to_string(),
            CommissionType::Lot => msg("bt.res.per_lot", "{n} per lot a side").replace("{n}", &fmt::money(props.commission)),
            CommissionType::Percent => msg("bt.res.pct_side", "{n}% a side").replace("{n}", &props.commission.to_string()),
            CommissionType::Order => msg("bt.res.per_order", "{n} per order a side").replace("{n}", &fmt::money(props.commission)),
        };
        let points = |v: f64| msg("bt.res.points", "{n} points").replace("{n}", &v.to_string());
        let assumed = [
            (msg("bt.res.market", "Market"), format!("{} · {}", display_symbol(&run.symbol), tf_label(&run.timeframe))),
            (msg("bt.res.capital", "Initial capital"), fmt::money(props.capital)),
            (msg("bt.res.order_size", "Order size"), size.replace("{n}", &props.size.to_string())),
            (msg("bt.res.pyramiding", "Pyramiding"), (if props.pyramiding == 1 { msg("bt.res.one_position", "{n} position") } else { msg("bt.res.n_positions", "{n} positions") }).replace("{n}", &props.pyramiding.to_string())),
            (msg("bt.res.leverage", "Leverage"), format!("1:{}", props.leverage)),
            (msg("bt.res.spread", "Spread"), props.spread.map_or_else(|| msg("bt.res.symbol_spread", "The symbol’s").to_string(), points)),
            (msg("bt.res.commission", "Commission"), commission),
            (msg("bt.res.slippage", "Slippage"), if props.slippage == 0.0 { msg("bt.res.none", "None").to_string() } else { points(props.slippage) }),
            (msg("bt.res.total_commission", "Total Commission"), fmt::money(run.detail.costs)),
        ]
        .into_iter()
        .fold(Column::new().spacing(8), |c, (name, value)| {
            c.push(row![text(name).size(12.5).color(p.text_muted), iced::widget::space::horizontal(), text(value).size(12.5).font(controls::semibold()).color(p.bright)])
        });

        let heads = head_figures(run, p).into_iter().map(|(name, value, color)| (name.to_string(), value, color)).collect();
        let body = column![
            figures(heads, width, p),
            rule::horizontal(1).style(line_style(p)),
            first,
            card(metrics, wide, p),
            card(halves(daily.into(), weekly.into(), wide), wide, p),
            card(self.calendar(run, width, p), wide, p),
            card(column![head(msg("bt.res.assumptions", "Account & Assumptions"), p), assumed].spacing(10), wide, p),
        ];
        page(body, p)
    }

    fn calendar<'a>(&'a self, run: &'a Shown, width: f32, p: ChartPalette) -> Element<'a, ResultMsg> {
        let zone = self.zone;
        let activity = memo(&self.activity, run.id, || build_activity(&run.detail.report.trades, run.to, 53, zone));
        let (mut green, mut red, mut best, mut worst, mut sum) = (0, 0, 0.0f64, 0.0f64, 0.0);
        for c in activity.cells.iter().filter(|c| c.trades > 0) {
            sum += c.net;
            green += u32::from(c.net > 0.0);
            red += u32::from(c.net < 0.0);
            best = best.max(c.net);
            worst = worst.min(c.net);
        }
        let average = if activity.active_days > 0 { sum / f64::from(activity.active_days) } else { 0.0 };
        let days = if activity.active_days == 1 { msg("bt.res.calendar_day", "{active} active day · {green} green / {red} red · Best streak {streak}") } else { msg("bt.res.calendar_days", "{active} active days · {green} green / {red} red · Best streak {streak}") };
        // The figures stand out of the sentence.
        let summary = days.split_inclusive('}').flat_map(|part| {
            let (words, name) = part.rsplit_once('{').unwrap_or((part, ""));
            let figure = match name {
                "active}" => Some((activity.active_days.to_string(), p.bright)),
                "green}" => Some((green.to_string(), p.up_text)),
                "red}" => Some((red.to_string(), p.down_text)),
                "streak}" => Some((format!("{}d", activity.best_streak), p.bright)),
                _ => None,
            };
            [Some(span(words.to_string()).color(p.text_muted)), figure.map(|(f, color)| span(f).font(controls::semibold()).color(color))]
        });
        let summary: iced::widget::text::Rich<'_, (), ResultMsg> = rich_text(summary.flatten().collect::<Vec<text::Span<'_, ()>>>()).size(11.5).line_height(1.4);
        let wide = width >= FULL;
        let counts = self.calendar_counts;
        let mode = toggle(&[(false, msg("bt.res.daily_pnl", "Daily P&L")), (true, msg("bt.res.trade_count", "Trade Count"))], counts, ResultMsg::CalendarCounts, p);
        let title = row![head(msg("bt.res.calendar", "Trading Calendar"), p), summary].spacing(10).align_y(Alignment::Center);
        let header: Element<'a, ResultMsg> = if width >= 700.0 {
            row![title, iced::widget::space::horizontal(), mode].align_y(Alignment::Center).into()
        } else {
            column![title, mode].spacing(8).into()
        };
        // Under 640 px the cells keep their size and the board scrolls, the latest weeks in view.
        let narrow = width - (if wide { 40.0 } else { 28.0 }) < CALENDAR_MIN;
        let side = if narrow { (CALENDAR_MIN - 36.0) / activity.weeks.max(1) as f32 } else { 25.0 };
        let plot = charts::plot(OwnedCalendar { key: charts::key((22, run.id, counts), p), activity, counts, p }, charts::CALENDAR_TOP + 7.0 * side);
        let plot: Element<'a, ResultMsg> = if narrow {
            scrollable(container(plot).width(CALENDAR_MIN))
                .direction(scrollable::Direction::Horizontal(scrollable::Scrollbar::new().width(4).scroller_width(4)))
                .anchor_right()
                .style(controls::scroll_style(p))
                .into()
        } else {
            plot
        };
        let day = |name: &'static str, v: f64| {
            let value = if v == 0.0 { fmt::money(0.0) } else { fmt::signed(v) };
            row![text(format!("{name}: ")).size(11).color(p.text_muted), text(value).size(11).font(controls::semibold()).color(tone_or(v, p.bright, p))]
        };
        let stats = row![
            day(msg("bt.res.best_day", "Best day"), best),
            day(msg("bt.res.worst_day", "Worst day"), worst),
            day(msg("bt.res.avg_day", "Avg active day"), average),
        ]
        .spacing(14);
        let faint = with_alpha(p.text, 0.08);
        let (from, to, swatches) = if counts {
            (msg("bt.res.less", "Less"), msg("bt.res.more", "More"), [faint, with_alpha(p.accent, 0.3), with_alpha(p.accent, 0.55), with_alpha(p.accent, 0.78), p.accent])
        } else {
            (msg("bt.res.loss", "Loss"), msg("bt.res.profit", "Profit"), [p.down_text, with_alpha(p.down_text, 0.38), faint, with_alpha(p.up_text, 0.38), p.up_text])
        };
        let small = |s: &'static str| text(s).size(11).color(p.text_muted);
        let key = swatches.into_iter().fold(row![small(from)], |line, c| line.push(container(Space::new()).width(10).height(10).style(move |_| filled(c, 2.5)))).push(small(to)).spacing(4).align_y(Alignment::Center);
        let foot = row![stats, iced::widget::space::horizontal(), key].align_y(Alignment::Center);
        column![header, plot, foot].spacing(10).into()
    }

    // ---- trades ----

    fn trade_list<'a>(&'a self, run: &'a Shown, width: f32, height: f32, p: ChartPalette) -> Element<'a, ResultMsg> {
        let trades = &run.detail.report.analytics.trade_details;
        let order = memo(&self.order, (run.id, self.sort, self.ascending, self.side, self.result), || trade_order(trades, self.side, self.result, self.sort, self.ascending));
        let bar = row![
            toggle(&[(0, msg("bt.res.all", "All")), (1, msg("bt.res.long", "Long")), (2, msg("bt.res.short", "Short"))], self.side, ResultMsg::TradeSide, p),
            toggle(&[(0, msg("bt.res.all", "All")), (1, msg("bt.res.winners", "Winners")), (2, msg("bt.res.losers", "Losers"))], self.result, ResultMsg::TradeResult, p),
        ]
        .spacing(6);
        let view = toggle(&[(true, msg("bt.res.detailed", "Detailed")), (false, msg("bt.res.compact", "Compact"))], self.detailed, ResultMsg::Detailed, p);
        let bar: Element<'a, ResultMsg> = if width >= 600.0 {
            row![bar, iced::widget::space::horizontal(), view].into()
        } else {
            column![bar, view].spacing(8).into()
        };

        let heading = |label: &'static str, col: Option<Col>, i: usize| -> Element<'a, ResultMsg> {
            let arrow = if col == Some(self.sort) { if self.ascending { " ↑" } else { " ↓" } } else { "" };
            let face = text(format!("{label}{arrow}")).size(11).font(controls::medium()).color(p.text_muted);
            let face = container(face).width(Length::Fill).align_x(column_align(i));
            let cell: Element<'a, ResultMsg> = match col {
                Some(col) => button(face).padding(0).style(controls::face(p, None, p.text_muted, Color::TRANSPARENT, 0.0)).on_press(ResultMsg::Sort(col)).into(),
                None => face.into(),
            };
            container(cell).width(Length::FillPortion(COLUMNS[i])).into()
        };
        let heads = Line::from_vec(vec![
            heading("#", Some(Col::Num), 0),
            heading(msg("bt.res.side", "Side"), None, 1),
            heading(msg("bt.res.entry", "Entry"), Some(Col::Opened), 2),
            heading(msg("bt.res.exit", "Exit"), None, 3),
            heading(msg("bt.res.size", "Size"), None, 4),
            heading("P&L", Some(Col::Net), 5),
            heading("MFE", Some(Col::Mfe), 6),
            heading("MAE", Some(Col::Mae), 7),
            heading(msg("bt.res.total", "Total"), Some(Col::Total), 8),
        ])
        .width(Length::Fill)
        .padding([7, 8]);

        let tall = if self.detailed { 48.0 } else { 32.5 };
        // The list and its headings take 60 % of the window.
        let most = (height * 0.6 - 23.4).max(200.0);
        let shown = (most / tall).ceil() as usize + 2;
        let offset = if self.scrolled.0 == run.id { self.scrolled.1 } else { 0.0 };
        let first = ((offset / tall) as usize).min(order.len().saturating_sub(shown));
        let rows = order.iter().skip(first).take(shown).filter_map(|&i| trades.get(i as usize)).map(|t| self.trade_row(run, t, tall, p));
        let after = order.len().saturating_sub(first + shown);
        let list = column![Space::new().height(first as f32 * tall)].extend(rows).push(Space::new().height(after as f32 * tall));
        let body: Element<'a, ResultMsg> = if order.is_empty() {
            container(text(msg("bt.res.no_match", "No matching closed trades.")).size(12).color(p.text_muted)).padding(20).center_x(Length::Fill).into()
        } else {
            let id = run.id;
            let list = scrollable(list)
                .height((order.len() as f32 * tall).min(most))
                .direction(controls::scrollbar())
                .style(controls::scroll_style(p))
                .on_scroll(move |v| ResultMsg::Scrolled(id, v.absolute_offset().y));
            // The scroll offset lives in the widget: a new key drops it.
            keyed_column([((id, self.list_gen), list.into())]).into()
        };
        let table = column![heads, rule::horizontal(1).style(line_style(p)), body];
        let table: Element<'a, ResultMsg> = if width >= 900.0 {
            table.into()
        } else {
            scrollable(table.width(700))
                .direction(scrollable::Direction::Horizontal(scrollable::Scrollbar::new().width(4).scroller_width(4)))
                .style(controls::scroll_style(p))
                .into()
        };
        container(column![bar, table].spacing(10)).padding([8.0, if width >= FULL { 20.0 } else { 14.0 }]).into()
    }

    fn trade_row<'a>(&self, run: &Shown, t: &TradeDetailRow, tall: f32, p: ChartPalette) -> Element<'a, ResultMsg> {
        let price = |v: f64| format!("{:.*}", run.digits as usize, v).trim_end_matches('0').trim_end_matches('.').to_string();
        let price = |v: f64| if run.digits == 0 { format!("{v:.0}") } else { price(v) };
        let small = |s: String| text(s).size(11).color(p.text_muted);
        let strong = |s: String| text(s).size(12.5).font(controls::medium()).color(p.bright);
        let fill = |i: usize, content: Element<'a, ResultMsg>| -> Element<'a, ResultMsg> {
            container(content).width(Length::FillPortion(COLUMNS[i])).align_x(column_align(i)).into()
        };
        let plain = |i: usize, s: String, color: Color| fill(i, text(s).size(12.5).color(color).wrapping(text::Wrapping::None).into());
        let when = |at: i64, value: f64, reason: &str| -> Element<'a, ResultMsg> {
            let reason = reason.to_uppercase();
            if self.detailed {
                column![row![small(trade_time(at, self.zone, true)), small(reason)].spacing(4), strong(price(value))].into()
            } else {
                row![small(format!("{} · ", trade_time(at, self.zone, false))), strong(price(value)), Space::new().width(4), text(reason).size(11).color(with_alpha(p.bright, 0.75))].align_y(Alignment::Center).into()
            }
        };
        let side = if t.side == Direction::Long { msg("bt.res.long", "Long") } else { msg("bt.res.short", "Short") };
        let line = Line::from_vec(vec![
            plain(0, t.num.to_string(), p.text_muted),
            plain(1, side.to_string(), p.bright),
            fill(2, when(t.opened_at, t.entry, "")),
            fill(3, when(t.closed_at, t.exit, &t.reason)),
            plain(4, t.volume.to_string(), p.bright),
            plain(5, fmt::signed(t.net), tone(t.net, p)),
            plain(6, usd(t.mfe), p.bright),
            plain(7, usd(t.mae), p.text_muted),
            plain(8, fmt::signed(t.cum_net), p.bright),
        ])
        .width(Length::Fill)
        .height(tall - 1.0)
        .padding([0, 8])
        .align_y(Alignment::Center);
        column![
            button(line).padding(0).width(Length::Fill).style(controls::face(p, None, p.text, Color::TRANSPARENT, 0.0)).on_press(ResultMsg::Show(t.opened_at, t.closed_at)),
            rule::horizontal(1).style(move |_| rule::Style { color: with_alpha(p.border, 0.5), radius: 0.0.into(), fill_mode: rule::FillMode::Full, snap: true }),
        ]
        .into()
    }

    // ---- compare ----

    fn compare_page<'a>(&'a self, entries: &'a [CompareEntry], oos: Option<&'a OosData>, width: f32, p: ChartPalette) -> Element<'a, ResultMsg> {
        let wide = width >= FULL;
        let mut key = std::hash::DefaultHasher::new();
        for e in entries {
            (&e.id, &e.name, e.slot).hash(&mut key);
            e.markets.iter().for_each(|m| m.id.hash(&mut key));
        }
        if let Some(o) = oos {
            (o.split, rules_key(&o.rules), o.spans.is.to_bits(), o.spans.oos.to_bits()).hash(&mut key);
        }
        let key = std::hash::Hasher::finish(&key);
        let sums = memo(&self.compared, key, || entries.iter().enumerate().map(|(i, e)| Summary { entry: i, ..summarize(e, oos) }).collect::<Vec<_>>());
        let Some(best) = sums.iter().max_by(|a, b| a.net_pct.total_cmp(&b.net_pct)) else {
            return page(column![container(text(msg("bt.res.nothing_compared", "Nothing to compare yet.")).size(13).color(p.text_muted)).padding(20)], p);
        };
        let markets = entries.first().map_or(0, |e| e.markets.len());
        let name_of = |s: &Summary| entries.get(s.entry).map_or("", |e| e.name.as_str()).to_string();
        let color_of = |s: &Summary| slot_color(entries.get(s.entry).map_or(0, |e| e.slot), p);

        let mut lead = if markets == 1 {
            msg("bt.res.lead_one", "Across {n} market, {name} made {net} with a worst drawdown of {dd}%.")
        } else {
            msg("bt.res.lead_many", "Across {n} markets, {name} made {net} with a worst drawdown of {dd}%.")
        }
        .replace("{n}", &markets.to_string())
        .replace("{name}", &format!("\u{1}{}\u{1}", name_of(best)))
        .replace("{net}", &signed_pct(best.net_pct, 1))
        .replace("{dd}", &format!("{:.1}", best.dd_pct));
        if let (Some(o), Some(held)) = (oos, sums.iter().filter(|s| s.sides.is_some()).max_by(|a, b| a.sides.map_or(0.0, |s| s.1).total_cmp(&b.sides.map_or(0.0, |s| s.1)))) {
            let months = (o.spans.oos / (30.44 * 86_400_000.0)).round();
            lead.push(' ');
            lead.push_str(
                &msg("bt.res.lead_oos", "Out of sample, {name} did best ({net} in the last {months} months).")
                    .replace("{name}", &format!("\u{1}{}\u{1}", name_of(held)))
                    .replace("{net}", &signed_pct(held.sides.map_or(0.0, |s| s.1), 1))
                    .replace("{months}", &months.to_string()),
            );
        }
        let lead = lead.split('\u{1}').enumerate().map(|(i, part)| {
            let part = span(part.to_string());
            if i % 2 == 1 { part.font(controls::semibold()).color(p.bright) } else { part.color(p.text) }
        });
        let lead: iced::widget::text::Rich<'_, (), ResultMsg> = rich_text(lead.collect::<Vec<text::Span<'_, ()>>>()).size(13).line_height(1.55);
        let most = sums.iter().filter_map(|s| s.sides).fold(1e-9f64, |m, (a, b)| m.max(a.abs()).max(b.abs()));
        // As many as fit at 190 px, sharing the width.
        let room = width - if wide { 40.0 } else { 28.0 };
        let per_line = ((room + 10.0) / 200.0).floor().max(1.0);
        let tile_width = ((room + 10.0) / per_line - 10.0).floor();
        let tiles = sums.iter().fold(Line::new().spacing(10), |line, s| {
            let mut tile = column![
                named(name_of(s), color_of(s), p),
                text(signed_pct(s.net_pct, 1)).size(20).line_height(1.1).font(controls::semibold()).color(tone(s.net_pct, p)),
                text(format!("PF {} · DD {:.1}% · {} {}", factor(s.pf), s.dd_pct, s.trades, msg("bt.res.trades_word", "trades"))).size(11).color(p.text_muted),
            ]
            .spacing(6);
            if let Some((is, out)) = s.sides {
                for (label, v, alpha) in [("IS", is, 1.0), ("OOS", out, 0.55)] {
                    tile = tile.push(
                        row![
                            text(label).size(11).color(p.text_muted).width(28),
                            signed_strip(v / most, with_alpha(color_of(s), alpha), p),
                            text(signed_pct(v, 1)).size(11).font(controls::semibold()).color(tone(v, p)).width(52).align_x(Alignment::End),
                        ]
                        .spacing(6)
                        .align_y(Alignment::Center),
                    );
                }
            }
            if let Some(verdict) = s.verdict {
                let (words, ink) = match verdict {
                    Verdict::Holds => (msg("bt.res.holds", "Holds up"), p.up_text),
                    Verdict::Fades => (msg("bt.res.fades", "Fades"), p.warning),
                    Verdict::Overfit => (msg("bt.res.overfit", "Overfit"), p.down_text),
                    Verdict::Few => (msg("bt.res.few", "Too few trades"), p.warning),
                };
                tile = tile.push(controls::badge(words, ink, p));
            }
            let id = entries.get(s.entry).map_or_else(String::new, |e| e.id.clone());
            line.push(button(tile).width(tile_width).padding([10, 12]).style(controls::face(p, None, p.text, p.border, 6.0)).on_press(ResultMsg::Focus(id)))
        });

        let drawdown = self.compare_drawdown;
        let series: Arc<Vec<charts::Series>> = Arc::new(
            sums.iter()
                .map(|s| {
                    let base = s.base;
                    let mut high = 0.0f64;
                    charts::Series {
                        name: name_of(s),
                        color: color_of(s),
                        dashed: entries.get(s.entry).is_some_and(|e| e.slot >= 3),
                        xs: s.curve.iter().map(|c| c.x).collect(),
                        ys: s
                            .curve
                            .iter()
                            .map(|c| {
                                if !drawdown {
                                    return c.y / base * 100.0;
                                }
                                high = high.max(c.y);
                                -((high - c.y) / (base + high)) * 100.0
                            })
                            .collect(),
                    }
                })
                .collect(),
        );
        let keys = series.iter().map(|s| (s.name.clone(), s.color)).collect::<Vec<_>>();
        let mode = toggle(&[(false, msg("bt.res.net_pct", "Net %")), (true, msg("bt.res.drawdown", "Drawdown"))], drawdown, ResultMsg::CompareDrawdown, p);
        let equity = column![
            row![head(msg("bt.res.equity_all", "Equity, all markets"), p), iced::widget::space::horizontal(), mode].align_y(Alignment::Center),
            charts::plot(charts::Lines { key: charts::key((30, key, drawdown), p), series, split: oos.map(|o| o.split as f64), zone: self.zone, p }, 252.0),
            // The key to a line chart is a stroke of the line's colour.
            keys.into_iter()
                .fold(Line::new().spacing(14), |line, (name, color)| {
                    let stroke = container(Space::new()).width(16).height(2).style(move |_| filled(color, 0.0));
                    line.push(row![stroke, text(name).size(11.5).color(p.text_muted)].spacing(6).align_y(Alignment::Center))
                })
                .wrap(),
        ]
        .spacing(10);

        let labels = market_labels(entries);
        let by_market = labels
            .iter()
            .map(|label| {
                let bars = sums
                    .iter()
                    .filter_map(|s| {
                        let e = entries.get(s.entry)?;
                        let m = e.markets.iter().find(|m| &market_label(m) == label)?;
                        let stats = &m.detail.report.stats;
                        let v = stats.net / m.props.capital * 100.0;
                        let facts = format!("PF {} · DD {:.1}% · {} {}", number(stats.profit_factor, 2), m.detail.report.max_drawdown_pct * 100.0, stats.trades, msg("bt.res.trades_word", "trades"));
                        Some(charts::GroupBar {
                            value: v,
                            color: color_of(s),
                            hatched: false,
                            tip: vec![(format!("{} · {label}", e.name), p.text), (signed_pct(v, 2), tone(v, p)), (facts, p.text_muted)],
                        })
                    })
                    .collect();
                (label.clone(), bars)
            })
            .collect();
        let markets_card = column![head(msg("bt.res.net_by_market", "Net by market"), p), charts::plot(charts::Groups { key: charts::key((31, key), p), groups: by_market, p }, 172.0)].spacing(10);
        let split_card = sums.iter().any(|s| s.sides.is_some()).then(|| {
            let groups = sums
                .iter()
                .filter_map(|s| {
                    let (is, out) = s.sides?;
                    let bar = |value: f64, hatched: bool, which: &str| charts::GroupBar {
                        value,
                        color: color_of(s),
                        hatched,
                        tip: vec![(format!("{} · {which}", name_of(s)), p.text), (signed_pct(value, 2), tone(value, p))],
                    };
                    Some((name_of(s), vec![bar(is, false, msg("bt.res.in_sample", "In sample")), bar(out, true, msg("bt.res.out_of_sample", "Out of sample"))]))
                })
                .collect();
            column![
                head(msg("bt.res.is_vs_oos", "In-sample vs out-of-sample"), p),
                charts::plot(charts::Groups { key: charts::key((32, key), p), groups, p }, 172.0),
                legend(vec![(msg("bt.res.in_sample", "In sample"), p.text_muted), (msg("bt.res.out_of_sample", "Out of sample"), with_alpha(p.text_muted, 0.5))], p),
            ]
            .spacing(10)
        });
        let bars: Element<'a, ResultMsg> = match split_card {
            Some(split) => grid_2(markets_card.into(), split.into(), wide, p),
            None => card(markets_card, wide, p),
        };

        let exits = |e: &'a CompareEntry| e.markets.iter().flat_map(|m| m.detail.exit_reasons.iter().map(|r| r.1.as_str())).collect::<Vec<_>>();
        let every: Vec<&str> = entries.iter().flat_map(exits).collect();
        let global = exit_mix(&every, 5);
        let known: HashSet<&str> = global.iter().map(|g| g.0.as_str()).filter(|r| *r != "Other").collect();
        let shade = |i: usize| with_alpha(p.text, [0.72, 0.52, 0.36, 0.22, 0.12][i.min(4)]);
        let mut mix = Column::new().spacing(8);
        for s in sums.iter() {
            let Some(e) = entries.get(s.entry) else { continue };
            let own = exits(e);
            let total = own.len().max(1);
            let bar = global.iter().enumerate().fold(Line::new().spacing(2).height(14), |line, (i, (reason, _))| {
                let n = own.iter().map(|r| r.trim()).filter(|r| if reason == "Other" { !known.contains(r) } else { r == reason }).count();
                if n == 0 {
                    return line;
                }
                let color = shade(i);
                let portion = (n * 1000 / total).max(1) as u16;
                line.push(container(Space::new()).width(Length::FillPortion(portion)).height(14).style(move |_| filled(color, 2.0)))
            });
            mix = mix.push(row![container(dotted(e.name.clone(), color_of(s), p)).width(140), bar.width(Length::Fill)].spacing(10).align_y(Alignment::Center));
        }
        let mix_legend = legend_owned(global.iter().enumerate().map(|(i, g)| (g.0.clone(), shade(i))).collect(), p);
        let endings = column![head(msg("bt.res.how_end", "How trades end"), p), mix, mix_legend].spacing(10);

        let metric = self.heat;
        let value = |e: &CompareEntry, label: &str| {
            let m = e.markets.iter().find(|m| market_label(m) == label)?;
            let report = &m.detail.report;
            match metric {
                0 => Some(report.stats.net / m.props.capital * 100.0),
                1 => report.stats.profit_factor,
                _ => Some(report.max_drawdown_pct * 100.0),
            }
        };
        let score = |v: f64| match metric {
            0 => v,
            1 => v - 1.0,
            _ => -v,
        };
        let order: Vec<&CompareEntry> = sums.iter().filter_map(|s| entries.get(s.entry)).collect();
        let strongest = labels.iter().flat_map(|l| order.iter().filter_map(move |e| value(e, l))).map(|v| score(v).abs()).filter(|v| v.is_finite()).fold(1e-9, f64::max);
        let cell = |content: Element<'a, ResultMsg>| container(content).width(Length::FillPortion(2)).padding([7, 8]).align_x(iced::alignment::Horizontal::Right);
        let mut heat = column![order.iter().fold(row![container(text(msg("bt.res.market", "Market")).size(11).color(p.text_muted)).width(Length::FillPortion(2)).padding([7, 8])], |line, e| {
            line.push(cell(dotted(e.name.clone(), slot_color(e.slot, p), p)))
        })];
        for label in &labels {
            let mut line = row![container(text(label.clone()).size(12.5).color(p.bright)).width(Length::FillPortion(2)).padding([7, 8])];
            for e in &order {
                line = line.push(match value(e, label) {
                    None => cell(text("—").size(12.5).color(p.text_muted).into()),
                    Some(v) => {
                        let sc = if v.is_finite() { score(v) } else { 1.0 };
                        let words = match metric {
                            0 => signed_pct(v, 1),
                            1 => factor(Some(v)),
                            _ => format!("{v:.1}%"),
                        };
                        let strength = (sc.abs() / strongest).min(1.0) as f32;
                        let ground = with_alpha(if sc >= 0.0 { p.up_text } else { p.down_text }, 0.04 + strength * 0.22);
                        cell(text(words).size(12.5).font(controls::medium()).color(tone_or(sc, p.bright, p)).into()).style(move |_| filled(ground, 0.0))
                    }
                });
            }
            heat = heat.push(rule::horizontal(1).style(line_style(p))).push(line);
        }
        let choose = toggle(&[(0, msg("bt.res.net_pct", "Net %")), (1, "PF"), (2, msg("bt.res.max_dd", "Max DD"))], metric, ResultMsg::Heat, p);
        let heat = column![row![head(msg("bt.res.market_strategy", "Market × strategy"), p), iced::widget::space::horizontal(), choose].align_y(Alignment::Center), heat].spacing(10);

        let top = column![lead, tiles.wrap().vertical_spacing(10)].spacing(10);
        page(column![container(top).padding(iced::Padding { top: 14.0, bottom: 16.0, ..inset(wide) }), card(equity, wide, p), bars, card(endings, wide, p), card(heat, wide, p)], p)
    }

    // ---- out of sample ----

    /// The out-of-sample block of the Sweep page.
    pub fn oos<'a>(&'a self, o: &'a OosData, width: f32, p: ChartPalette) -> Element<'a, ResultMsg> {
        let wide = width >= FULL;
        let mut key = std::hash::DefaultHasher::new();
        for m in &o.markets {
            (Arc::as_ptr(&m.stats) as usize, m.stats.len(), &m.label).hash(&mut key);
        }
        (rules_key(&o.rules), o.spans.is.to_bits(), o.spans.oos.to_bits(), o.capital.to_bits()).hash(&mut key);
        let key = charts::key(std::hash::Hasher::finish(&key), p);
        let facts = memo(&self.split, key, || oos_facts(o, p));
        let sum = &facts.sum;
        let percent = |v: f64| signed_pct(v, 1);
        let median = facts.median.map(|m| m / o.capital * 100.0);
        let tiles = [
            (msg("bt.res.combinations", "Combinations"), sum.combos.to_string(), p.bright, msg("bt.res.n_hold", "{n} hold up").replace("{n}", &sum.holds.to_string())),
            (
                msg("bt.res.profitable_oos", "Profitable OOS"),
                if sum.combos > 0 { format!("{}%", (sum.profitable_oos as f64 / sum.combos as f64 * 100.0).round()) } else { "—".into() },
                p.bright,
                msg("bt.res.of_all", "of all combinations").to_string(),
            ),
            (msg("bt.res.median_oos", "Median OOS"), median.map_or("—".into(), percent), median.map_or(p.bright, |v| tone(v, p)), msg("bt.res.every_combo", "every combination").to_string()),
            (
                msg("bt.res.best_is_oos", "Best IS → OOS"),
                o.best.map_or("—".into(), |b| percent(b.1)),
                o.best.map_or(p.bright, |b| tone(b.1, p)),
                o.best.map_or_else(String::new, |b| format!("IS {} · {}", percent(b.0), msg("bt.res.raw_pick", "raw pick"))),
            ),
            (
                msg("bt.res.best_holding", "Best that holds up"),
                o.best_holding.map_or("—".into(), |b| percent(b.1)),
                o.best_holding.map_or(p.bright, |b| tone(b.1, p)),
                o.best_holding.map_or_else(|| msg("bt.res.none_passes", "none passes the rules").to_string(), |b| format!("IS {} · PF {}", percent(b.0), factor(b.2))),
            ),
        ];
        let tiles = tiles.into_iter().enumerate().map(|(i, (name, value, color, sub))| {
            let tile = column![text(name).size(13).color(p.text_muted), text(value).size(20).font(controls::semibold()).color(color)];
            // The last two say it without a note where three stand in a line.
            if i < 3 || width > 820.0 { tile.push(text(sub).size(11).color(p.text_muted)) } else { tile }
        });
        let across = if width > 820.0 { 5 } else if width > 520.0 { 3 } else { 2 };
        let mut lines = Column::new().spacing(10);
        let mut tiles = tiles.peekable();
        while tiles.peek().is_some() {
            let line = (0..across).fold(Line::new().spacing(24), |row, _| match tiles.next() {
                Some(tile) => row.push(tile.width(Length::Fill)),
                None => row.push(Space::new().width(Length::Fill)),
            });
            lines = lines.push(line);
        }
        let tiles = lines;
        let pace = o.spans.oos / o.spans.is;
        let tip = move |market: usize, index: usize| -> Vec<(String, Color)> {
            let Some(m) = o.markets.get(market) else { return Vec::new() };
            let at = index * oos::SPLIT_STRIDE;
            let part = |offset: usize| m.stats.get(at + offset).map_or(0.0, |v| v / o.capital * 100.0);
            let check = oos::check_combo(&m.stats, &m.axes, index, o.spans, &o.rules);
            let inputs = combination_at(&Default::default(), &m.axes, index as u64);
            let inputs = inputs.iter().map(|(k, v)| format!("{k} {v}")).collect::<Vec<_>>().join(" · ");
            let cut = check.and_then(|c| c.cut);
            let mut lines = vec![
                (m.label.clone(), p.bright),
                (format!("IS {} · OOS {}", signed_pct(part(oos::IS_NET), 1), signed_pct(part(oos::OOS_NET), 1)), tone(part(oos::OOS_NET), p)),
                (inputs, p.text_muted),
                (cut.map_or_else(|| msg("bt.res.holds", "Holds up").to_string(), |c| cut_label(c, &o.rules)), if cut.is_some() { p.warning } else { p.up_text }),
            ];
            if check.is_some_and(|c| c.peak) {
                lines.push((msg("bt.res.peak_warning", "⚠ Lone peak: its neighbors did far worse").to_string(), p.warning));
            }
            lines
        };
        let mut keys = vec![
            (msg("bt.res.holds", "Holds up"), p.up_text),
            (msg("bt.res.oos_loses", "OOS loses"), p.down_text),
            (msg("bt.res.other_cuts", "Other cuts"), with_alpha(p.text_muted, p.text_muted.a * 0.45)),
            (msg("bt.res.lone_peak_warning", "Lone peak (warning)"), p.warning),
            (msg("bt.res.same_pace", "Same pace as in sample"), p.text_muted),
        ];
        let shown = (facts.seen > facts.dots.len()).then(|| {
            msg("bt.res.shown_of", "{shown} of {all} shown").replace("{shown}", &facts.dots.len().to_string()).replace("{all}", &facts.seen.to_string())
        });
        let scatter = column![
            head(msg("bt.res.scatter_title", "Each combination: in sample vs out of sample"), p),
            charts::plot(OwnedCloud { key, facts: facts.clone(), pace, tip: Box::new(tip), p }, 260.0),
            marked_legend(std::mem::take(&mut keys), p),
        ]
        .push(shown.map(|s| text(s).size(11).color(p.text_muted)))
        .spacing(10);

        let faint = with_alpha(p.text_muted, p.text_muted.a * 0.45);
        let total = sum.combos.max(1) as f32;
        let cut_row = |name: String, n: usize, color: Color| {
            row![text(name).size(11.5).line_height(1.4).color(p.text).width(110), strip(n as f32 / total, color, p), text(n.to_string()).size(11.5).font(controls::medium()).color(p.bright).width(44).align_x(Alignment::End)]
                .spacing(10)
                .align_y(Alignment::Center)
        };
        let mut cuts = column![cut_row(msg("bt.res.holds", "Holds up").to_string(), sum.holds, p.up_text)].spacing(6);
        if sum.flagged > 0 {
            cuts = cuts.push(cut_row(msg("bt.res.of_which_peak", "⚠ of which lone peak").to_string(), sum.flagged, with_alpha(p.warning, 0.45)));
        }
        for (cut, n, color) in [
            (Cut::Few, sum.cuts.few, faint),
            (Cut::IsLoss, sum.cuts.is_loss, faint),
            (Cut::OosLoss, sum.cuts.oos_loss, p.down_text),
            (Cut::Fades, sum.cuts.fades, p.warning),
            (Cut::Peak, sum.cuts.peak, p.warning),
        ] {
            if cut != Cut::Peak || o.rules.cut_peaks {
                cuts = cuts.push(cut_row(cut_label(cut, &o.rules), n, color));
            }
        }
        let rules = o.rules;
        let names = [
            msg("bt.res.rule_trades", "Trades in sample ≥"),
            msg("bt.res.rule_pf", "OOS profit factor ≥"),
            msg("bt.res.rule_keep", "OOS keeps ≥ % of IS pace"),
            msg("bt.res.rule_neighbor", "Lone peak: neighbors < % of IS"),
        ];
        let mut ruled = column![Space::new().height(4), rule::horizontal(1).style(line_style(p)), Space::new().height(10)];
        for (i, name) in names.into_iter().enumerate() {
            let value = self.rule_text.as_ref().filter(|(f, t)| *f == i && with_rule(rules, i, t).is_none_or(|r| r == rules)).map_or_else(|| rule_value(&rules, i), |(_, t)| t.clone());
            let box_ = controls::field("", &value, move |v| ResultMsg::Rule(i, v, rules), p).size(12).line_height(1.4).padding([4, 8]).width(64);
            ruled = ruled.push(row![text(name).size(11.5).color(p.text_muted), iced::widget::space::horizontal(), box_].align_y(Alignment::Center)).push(Space::new().height(6));
        }
        ruled = ruled.push(
            row![
                text(msg("bt.res.cut_peaks", "Also cut lone peaks")).size(11.5).color(p.text_muted),
                iced::widget::space::horizontal(),
                controls::small_switch(rules.cut_peaks, Some(ResultMsg::CutPeaks(OverfitRules { cut_peaks: !rules.cut_peaks, ..rules })), p),
            ]
            .align_y(Alignment::Center),
        );
        let why = column![head(msg("bt.res.why_cut", "Why combinations are cut"), p), cuts, ruled].spacing(10);
        let top = column![
            row![
                text(msg("bt.res.oos_note", "Runs rank on the in-sample part only; the held-back part scores them.")).size(11).color(p.text_muted).width(Length::Fill),
                controls::small_switch(o.hide_overfit, Some(ResultMsg::HideOverfit(!o.hide_overfit)), p),
                text(msg("bt.res.hide_overfit", "Hide overfit")).size(13).color(p.text),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
            tiles,
        ]
        .spacing(11);
        let halves = grid_2(scatter.into(), why.into(), wide, p);
        let top = container(top).padding(iced::Padding { top: 9.0, bottom: 15.0, ..inset(wide) });
        column![rule::horizontal(1).style(line_style(p)), top, halves].into()
    }
}

/// The calendar's and the scatter's data are cached here, so their plots hold it themselves.
struct OwnedCalendar {
    key: u64,
    activity: Arc<Activity>,
    counts: bool,
    p: ChartPalette,
}

impl OwnedCalendar {
    fn plot(&self) -> charts::Calendar<'_> {
        charts::Calendar { key: self.key, activity: &self.activity, counts: self.counts, p: self.p }
    }
}

impl charts::Plot for OwnedCalendar {
    fn key(&self) -> u64 {
        self.key
    }
    fn paint(&self, frame: &mut iced::widget::canvas::Frame) {
        self.plot().paint(frame)
    }
    fn hover(&self, frame: &mut iced::widget::canvas::Frame, at: iced::Point) {
        self.plot().hover(frame, at)
    }
}

type Tip<'a> = Box<dyn Fn(usize, usize) -> Vec<(String, Color)> + 'a>;

struct OwnedCloud<'a> {
    key: u64,
    facts: Arc<OosFacts>,
    pace: f64,
    tip: Tip<'a>,
    p: ChartPalette,
}

impl OwnedCloud<'_> {
    fn plot(&self) -> charts::Cloud<'_, &Tip<'_>> {
        charts::Cloud { key: self.key, dots: &self.facts.dots, pace: self.pace, tip: &self.tip, p: self.p }
    }
}

impl charts::Plot for OwnedCloud<'_> {
    fn key(&self) -> u64 {
        self.key
    }
    fn paint(&self, frame: &mut iced::widget::canvas::Frame) {
        self.plot().paint(frame)
    }
    fn hover(&self, frame: &mut iced::widget::canvas::Frame, at: iced::Point) {
        self.plot().hover(frame, at)
    }
}

// ---- compare and out-of-sample figures ----

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Holds,
    Fades,
    Overfit,
    Few,
}

pub struct Summary {
    /// Its place in the entries.
    pub entry: usize,
    /// The capital of every market together.
    pub base: f64,
    pub net_pct: f64,
    pub dd_pct: f64,
    pub pf: Option<f64>,
    pub trades: usize,
    pub curve: Vec<Sample>,
    /// In-sample and out-of-sample net, in percent.
    pub sides: Option<(f64, f64)>,
    pub verdict: Option<Verdict>,
}

pub fn summarize(entry: &CompareEntry, o: Option<&OosData>) -> Summary {
    let m = entry.markets.len().max(1);
    let base = entry.markets.first().map_or(1.0, |x| x.props.capital).max(1.0) * m as f64;
    let net: f64 = entry.markets.iter().map(|x| x.detail.report.stats.net).sum();
    let curves: Vec<Vec<Sample>> = entry.markets.iter().map(|x| x.detail.report.equity.clone()).collect();
    let curve = sum_curves(&curves, 320);
    let all: Vec<(i64, f64)> = entry.markets.iter().flat_map(|x| x.detail.report.analytics.trade_details.iter().map(|t| (t.opened_at, t.net))).collect();
    let total = split_trades(&all, i64::MAX).0;
    let pf_of = |gross_win: f64, gross_loss: f64| if gross_loss > 0.0 { Some(gross_win / gross_loss) } else { (gross_win > 0.0).then_some(f64::INFINITY) };
    let (mut sides, mut verdict) = (None, None);
    if let Some(o) = o {
        let (is, out) = split_trades(&all, o.split);
        sides = Some((is.net / base * 100.0, out.net / base * 100.0));
        let figures = |s: zentra_algo::compare::SideFigures| RunFigures {
            net: s.net,
            trades: s.trades as u32,
            profit_factor: pf_of(s.gross_win, s.gross_loss),
            win_rate: None,
            max_drawdown: 0.0,
            split: None,
        };
        let split = Split { is: Box::new(figures(is)), oos: Box::new(figures(out)) };
        let rules = OverfitRules { min_trades: o.rules.min_trades.saturating_mul(m as u32), ..o.rules };
        verdict = Some(match oos::cut_of(&split, oos::keep_ratio(&split, o.spans.is, o.spans.oos), &rules) {
            None => Verdict::Holds,
            Some(Cut::Few) => Verdict::Few,
            Some(Cut::Fades) => Verdict::Fades,
            Some(_) => Verdict::Overfit,
        });
    }
    Summary {
        entry: 0,
        base,
        net_pct: net / base * 100.0,
        dd_pct: curve_drawdown(&curve.iter().map(|c| c.y).collect::<Vec<_>>(), base) * 100.0,
        pf: pf_of(total.gross_win, total.gross_loss),
        trades: total.trades,
        curve,
        sides,
        verdict,
    }
}

struct OosFacts {
    sum: SplitSummary,
    median: Option<f64>,
    dots: Vec<charts::Dot>,
    seen: usize,
}

const MAX_DOTS: usize = 2500;

fn oos_facts(o: &OosData, p: ChartPalette) -> OosFacts {
    let mut sum = SplitSummary::default();
    let mut medians = Vec::new();
    for m in &o.markets {
        let s = oos::summarize_split(&m.stats, &m.axes, o.spans, &o.rules);
        sum.combos += s.combos;
        sum.holds += s.holds;
        sum.profitable_oos += s.profitable_oos;
        sum.flagged += s.flagged;
        sum.cuts.few += s.cuts.few;
        sum.cuts.is_loss += s.cuts.is_loss;
        sum.cuts.oos_loss += s.cuts.oos_loss;
        sum.cuts.fades += s.cuts.fades;
        sum.cuts.peak += s.cuts.peak;
        sum.median_oos = s.median_oos;
    }
    // A reservoir sample of the combinations that ran, the same for the same data.
    let mut seed = 1u32;
    let mut picked: Vec<(usize, usize)> = Vec::new();
    let mut seen = 0usize;
    for (mi, m) in o.markets.iter().enumerate() {
        for (i, combo) in m.stats.as_chunks::<{ oos::SPLIT_STRIDE }>().0.iter().enumerate() {
            if !combo[oos::IS_NET].is_finite() {
                continue;
            }
            medians.push(combo[oos::OOS_NET]);
            seen += 1;
            if picked.len() < MAX_DOTS {
                picked.push((mi, i));
            } else {
                seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12345);
                let j = (f64::from(seed) / 4_294_967_296.0 * seen as f64) as usize;
                if j < MAX_DOTS {
                    picked[j] = (mi, i);
                }
            }
        }
    }
    let median = if o.markets.len() > 1 {
        medians.sort_by(f64::total_cmp);
        let mid = medians.len() / 2;
        match medians.len() {
            0 => None,
            n if n % 2 == 1 => Some(medians[mid]),
            _ => Some((medians[mid - 1] + medians[mid]) / 2.0),
        }
    } else {
        sum.median_oos
    };
    let dots = picked
        .into_iter()
        .filter_map(|(mi, i)| {
            let m = o.markets.get(mi)?;
            let check = oos::check_combo(&m.stats, &m.axes, i, o.spans, &o.rules)?;
            let at = i * oos::SPLIT_STRIDE;
            let color = match check.cut {
                None => p.up_text,
                Some(Cut::OosLoss) => p.down_text,
                Some(_) => with_alpha(p.text_muted, 0.6),
            };
            Some(charts::Dot { x: m.stats.get(at + oos::IS_NET)? / o.capital * 100.0, y: m.stats.get(at + oos::OOS_NET)? / o.capital * 100.0, color, ring: check.peak, tip: (mi, i) })
        })
        .collect();
    OosFacts { sum, median, dots, seen }
}

pub fn cut_label(cut: Cut, rules: &OverfitRules) -> String {
    match cut {
        Cut::Few => msg("bt.res.few", "Too few trades").to_string(),
        Cut::IsLoss => msg("bt.res.is_loses", "Loses in sample").to_string(),
        Cut::OosLoss => msg("bt.res.oos_pf_below", "OOS PF < {n}").replace("{n}", &rules.min_oos_pf.to_string()),
        Cut::Fades => msg("bt.res.oos_keeps_below", "OOS keeps < {n}%").replace("{n}", &(rules.min_keep * 100.0).round().to_string()),
        Cut::Peak => msg("bt.res.lone_peak", "Lone peak").to_string(),
    }
}

fn rules_key(r: &OverfitRules) -> (u32, u64, u64, u64, bool) {
    (r.min_trades, r.min_oos_pf.to_bits(), r.min_keep.to_bits(), r.min_neighbor.to_bits(), r.cut_peaks)
}

fn rule_value(r: &OverfitRules, field: usize) -> String {
    match field {
        0 => r.min_trades.to_string(),
        1 => r.min_oos_pf.to_string(),
        2 => (r.min_keep * 100.0).round().to_string(),
        _ => (r.min_neighbor * 100.0).round().to_string(),
    }
}

/// The rules with one field read from `typed`; `None` for anything but a number from 0 up.
pub fn with_rule(rules: OverfitRules, field: usize, typed: &str) -> Option<OverfitRules> {
    let v: f64 = typed.trim().parse().ok().filter(|v: &f64| v.is_finite() && *v >= 0.0)?;
    Some(match field {
        0 => OverfitRules { min_trades: v.round() as u32, ..rules },
        1 => OverfitRules { min_oos_pf: v, ..rules },
        2 => OverfitRules { min_keep: v / 100.0, ..rules },
        _ => OverfitRules { min_neighbor: v / 100.0, ..rules },
    })
}

// ---- words and numbers ----

fn tone_or(v: f64, flat: Color, p: ChartPalette) -> Color {
    if v > 0.0 { p.up_text } else if v < 0.0 { p.down_text } else { flat }
}

pub fn tone(v: f64, p: ChartPalette) -> Color {
    tone_or(v, p.bright, p)
}

/// Money with a true minus and no plus.
pub(crate) fn usd(v: f64) -> String {
    if !v.is_finite() {
        return "—".into();
    }
    format!("{}{}", if v < 0.0 { "−" } else { "" }, fmt::money(v.abs()))
}

pub(crate) fn number(v: Option<f64>, digits: usize) -> String {
    v.filter(|v| v.is_finite()).map_or("—".into(), |v| format!("{v:.digits$}"))
}

/// A profit factor, endless without a loss.
pub(crate) fn factor(v: Option<f64>) -> String {
    match v {
        Some(v) if v == f64::INFINITY => "∞".into(),
        v => number(v, 2),
    }
}

pub fn signed_pct(v: f64, digits: usize) -> String {
    if !v.is_finite() {
        return "—".into();
    }
    format!("{}{:.digits$}%", if v > 0.0 { "+" } else if v < 0.0 { "−" } else { "" }, v.abs())
}

pub(crate) fn cagr(v: Option<f64>) -> String {
    let Some(p) = v.map(|v| v * 100.0).filter(|v| v.is_finite()) else { return "—".into() };
    if p.abs() >= 1e6 {
        format!("{:.1}M%", p / 1e6)
    } else if p.abs() >= 1e4 {
        format!("{:.1}k%", p / 1e3)
    } else {
        format!("{p:.2}%")
    }
}

fn display_symbol(symbol: &str) -> &str {
    symbol.split_once(':').map_or(symbol, |s| s.1)
}

fn tf_label(tf: &str) -> String {
    match tf.parse::<u32>() {
        Ok(n) if n % 60 == 0 => format!("{}h", n / 60),
        Ok(n) => format!("{n}m"),
        Err(_) => tf.to_string(),
    }
}

fn market_label(run: &Shown) -> String {
    format!("{} {}", display_symbol(&run.symbol), tf_label(&run.timeframe))
}

fn market_labels(entries: &[CompareEntry]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for label in entries.iter().flat_map(|e| e.markets.iter().map(market_label)) {
        if !out.contains(&label) {
            out.push(label);
        }
    }
    out
}

/// `Dec 18, 16:00`, or with the weekday and year.
fn trade_time(at: i64, zone: Zone, long: bool) -> String {
    let days = time::local_day(at, zone);
    let (y, m, d) = time::civil_from_days(days);
    let (h, min) = time::local_clock(at, zone);
    let month = charts::month_name(m);
    if long {
        let weekday: String = time::WEEKDAYS[time::weekday(days) as usize].chars().take(3).collect();
        format!("{weekday}, {month} {d:02}, {y}, {h:02}:{min:02}")
    } else {
        format!("{month} {d:02}, {h:02}:{min:02}")
    }
}

/// The run's figures beside the curve.
/// The figures over a run: label, value, colour.
pub fn head_figures(run: &Shown, p: ChartPalette) -> Vec<(&'static str, String, Color)> {
    let report = &run.detail.report;
    let stats = &report.stats;
    let analytics = &report.analytics;
    let money = |v: f64| fmt::money(v);
    let dd = if report.max_drawdown != 0.0 { format!("−{}", money(report.max_drawdown)) } else { money(0.0) };
    let avg = analytics.trades_analysis.all.avg_pnl;
    let sharpe = if stats.trades > 0 { format!("{:.2}", analytics.performance.all.sharpe) } else { "—".into() };
    vec![
        (msg("backtest.fig.net", "Net"), fmt::signed(stats.net), tone(stats.net, p)),
        (msg("backtest.fig.pf", "PF"), fmt::ratio(stats.profit_factor), p.bright),
        (msg("backtest.fig.win", "Win"), fmt::pct(stats.win_rate), p.bright),
        (msg("backtest.fig.dd", "Max DD"), dd, p.bright),
        (msg("backtest.fig.sharpe", "Sharpe"), sharpe, p.bright),
        (msg("backtest.fig.trades", "Trades"), stats.trades.to_string(), p.bright),
        (msg("backtest.fig.avg", "Avg"), avg.map_or_else(|| "—".into(), fmt::signed), tone(avg.unwrap_or(0.0), p)),
    ]
}

pub fn side_figures(run: &Shown, p: ChartPalette) -> Vec<(&'static str, String, Color)> {
    let report = &run.detail.report;
    let sides = report.analytics.trades_analysis;
    let money = |name, v: Option<f64>| match v {
        Some(v) => (name, fmt::signed(v), tone(v, p)),
        None => (name, "—".to_string(), p.bright),
    };
    let share = |name, v: Option<f64>| (name, v.map_or("—".to_string(), |v| format!("{}%", (v * 100.0).round())), p.bright);
    vec![
        money(msg("bt.res.avg_win", "Avg win"), sides.all.avg_win),
        money(msg("bt.res.avg_loss", "Avg loss"), sides.all.avg_loss),
        money(msg("bt.res.best", "Best"), sides.all.largest_win),
        money(msg("bt.res.worst", "Worst"), sides.all.largest_loss),
        (msg("bt.res.loss_streak", "Loss streak"), report.stats.longest_loss_streak.to_string(), p.bright),
        (msg("bt.res.avg_hold", "Avg hold"), fmt::duration(report.stats.avg_hold_ms), p.bright),
        share(msg("bt.res.long_win", "Long win"), sides.long.win_rate),
        share(msg("bt.res.short_win", "Short win"), sides.short.win_rate),
    ]
}

// ---- shared pieces ----

/// As wide as their longest usual words.
const COLUMNS: [u16; 9] = [354, 479, 1525, 1925, 383, 599, 518, 599, 627];

fn column_align(i: usize) -> iced::alignment::Horizontal {
    if i < 4 { iced::alignment::Horizontal::Left } else { iced::alignment::Horizontal::Right }
}

/// The six colours of compared strategies, for a dark and a light ground.
pub(crate) fn slot_color(slot: usize, p: ChartPalette) -> Color {
    let dark = p.bg.r + p.bg.g + p.bg.b < 1.5;
    let hex: [u32; 6] = if dark { [0x338ced, 0xe76624, 0x9887ef, 0x0aac23, 0x22a9c2, 0xd28e05] } else { [0x257de0, 0xf47230, 0x8a5cc7, 0x008a17, 0x0e8fa6, 0xf2a600] };
    let v = hex[slot % 6];
    Color::from_rgb8((v >> 16) as u8, (v >> 8) as u8, v as u8)
}

fn filled(color: Color, radius: f32) -> container::Style {
    container::Style { background: Some(color.into()), border: iced::Border { radius: radius.into(), ..Default::default() }, ..Default::default() }
}

fn line_style(p: ChartPalette) -> impl Fn(&iced::Theme) -> rule::Style {
    move |_| rule::Style { color: p.border, radius: 0.0.into(), fill_mode: rule::FillMode::Full, snap: true }
}

fn head<'a>(title: &'a str, p: ChartPalette) -> iced::widget::Text<'a> {
    text(title).size(12.5).line_height(1.4).font(controls::semibold()).color(p.bright)
}

/// A row of choices in a grey track, as wide as its labels.
fn toggle<'a, T: PartialEq + Copy>(options: &[(T, &'a str)], chosen: T, on: impl Fn(T) -> ResultMsg, p: ChartPalette) -> Element<'a, ResultMsg> {
    controls::segmented(options, chosen, on, p)
}

/// The space around a part of a page.
fn inset(wide: bool) -> iced::Padding {
    let [top, side, bottom] = if wide { [14.0, 20.0, 18.0] } else { [12.0, 14.0, 16.0] };
    iced::Padding { top, right: side, bottom, left: side }
}

fn card<'a>(body: impl Into<Element<'a, ResultMsg>>, wide: bool, p: ChartPalette) -> Element<'a, ResultMsg> {
    column![rule::horizontal(1).style(line_style(p)), container(body).width(Length::Fill).padding(inset(wide))].into()
}

/// Two cards side by side in the full layout, one under the other when docked.
/// Two charts of one card: side by side, or one under the other.
fn halves<'a>(left: Element<'a, ResultMsg>, right: Element<'a, ResultMsg>, wide: bool) -> Element<'a, ResultMsg> {
    if wide {
        let half = |e| container(e).width(Length::FillPortion(1));
        row![half(left), half(right)].spacing(24).into()
    } else {
        column![left, right].spacing(12).into()
    }
}

fn grid_2<'a>(left: Element<'a, ResultMsg>, right: Element<'a, ResultMsg>, wide: bool, p: ChartPalette) -> Element<'a, ResultMsg> {
    if wide {
        let half = |e| container(e).width(Length::FillPortion(1)).padding(inset(true));
        column![rule::horizontal(1).style(line_style(p)), row![half(left), rule::vertical(1).style(line_style(p)), half(right)].height(Length::Shrink)].into()
    } else {
        column![card(left, false, p), card(right, false, p)].into()
    }
}

fn page<'a>(body: Column<'a, ResultMsg>, p: ChartPalette) -> Element<'a, ResultMsg> {
    scrollable(body.width(Length::Fill)).id(crate::state::backtest_app::PAGE).width(Length::Fill).height(Length::Fill).direction(controls::scrollbar()).style(controls::scroll_style(p)).into()
}

/// The figures over a page: a muted name over a large value.
fn figures<'a>(list: Vec<(String, String, Color)>, width: f32, p: ChartPalette) -> Element<'a, ResultMsg> {
    let wide = width >= FULL;
    let (gap, below, pad, size, tall) = if wide { (40.0, 12.0, [16.0, 20.0], 20.0, 26.0) } else { (28.0, 10.0, [12.0, 14.0], 17.0, 22.0) };
    let line = list.into_iter().fold(Line::new().spacing(gap), |line, (name, value, color)| {
        let value = text(value).size(size).line_height(iced::Pixels(tall)).font(controls::semibold()).color(color);
        line.push(column![text(name).size(13).line_height(iced::Pixels(18.0)).color(p.text_muted), value])
    });
    container(line.wrap().vertical_spacing(below)).padding(pad).into()
}

pub struct Row<'a> {
    name: &'a str,
    cells: [String; 3],
    colors: [Color; 3],
    /// A heading inside the table.
    sub: bool,
}

impl<'a> Row<'a> {
    fn plain(name: &'a str, cells: [String; 3], p: ChartPalette) -> Self {
        Self { name, cells, colors: [p.bright; 3], sub: false }
    }
}

fn table<'a>(heads: [&'a str; 4], rows: Vec<Row<'a>>, p: ChartPalette) -> Element<'a, ResultMsg> {
    let cell = |content: iced::widget::Text<'a>, first: bool| {
        let cell = container(content).width(Length::FillPortion(if first { 4 } else { 3 }));
        if first { cell } else { cell.align_x(iced::alignment::Horizontal::Right) }
    };
    let top = heads.into_iter().enumerate().fold(row![].padding([7, 8]), |line, (i, h)| line.push(cell(text(h).size(11).line_height(1.4).font(controls::medium()).color(p.text_muted), i == 0)));
    let mut out = column![top, rule::horizontal(1).style(line_style(p))];
    let count = rows.len();
    for (i, r) in rows.into_iter().enumerate() {
        let name = text(r.name).size(12.5).line_height(1.4).color(if r.sub { p.bright } else { p.text_muted });
        let name = if r.sub { name.font(controls::semibold()) } else { name };
        let mut line = row![cell(name, true)].padding(if r.sub { [10, 8] } else { [7, 8] });
        for (value, color) in r.cells.into_iter().zip(r.colors) {
            line = line.push(cell(text(value).size(12.5).line_height(1.4).color(color), false));
        }
        out = out.push(line);
        if i + 1 < count {
            out = out.push(rule::horizontal(1).style(move |_| rule::Style { color: with_alpha(p.border, if r.sub { 1.0 } else { 0.5 }), radius: 0.0.into(), fill_mode: rule::FillMode::Full, snap: true }));
        }
    }
    out.into()
}

fn dotted<'a>(label: String, color: Color, p: ChartPalette) -> Element<'a, ResultMsg> {
    row![container(Space::new()).width(8).height(8).style(move |_| filled(color, 4.0)), text(label).size(12).color(p.text)].spacing(6).align_y(Alignment::Center).into()
}

/// A strategy's name behind its dot.
fn named<'a>(name: String, color: Color, p: ChartPalette) -> Element<'a, ResultMsg> {
    row![container(Space::new()).width(8).height(8).style(move |_| filled(color, 4.0)), text(name).size(12).font(controls::semibold()).color(p.bright)].spacing(6).align_y(Alignment::Center).into()
}

fn legend_owned<'a>(keys: Vec<(String, Color)>, p: ChartPalette) -> Element<'a, ResultMsg> {
    keys.into_iter()
        .fold(Line::new().spacing(14), |line, (name, color)| {
            line.push(row![container(Space::new()).width(9).height(9).style(move |_| filled(color, 2.0)), text(name).size(11.5).color(p.text_muted)].spacing(5).align_y(Alignment::Center))
        })
        .wrap()
        .vertical_spacing(6)
        .into()
}

fn legend<'a>(keys: Vec<(&str, Color)>, p: ChartPalette) -> Element<'a, ResultMsg> {
    legend_owned(keys.into_iter().map(|(n, c)| (n.to_string(), c)).collect(), p)
}

/// The scatter's legend: a dot for a filled mark, a ring for the warning, dashes for the line.
fn marked_legend<'a>(keys: Vec<(&str, Color)>, p: ChartPalette) -> Element<'a, ResultMsg> {
    let count = keys.len();
    keys.into_iter()
        .enumerate()
        .fold(Line::new().spacing(14), |line, (i, (name, color))| {
            let mark: Element<'a, ResultMsg> = if i + 1 == count {
                text("- -").size(11.5).font(controls::bold()).color(color).into()
            } else if i + 2 == count {
                container(Space::new()).width(10).height(10).style(move |_| container::Style { border: iced::Border { color, width: 2.0, radius: 5.0.into() }, ..Default::default() }).into()
            } else {
                container(Space::new()).width(10).height(10).style(move |_| filled(color, 5.0)).into()
            };
            line.push(row![mark, text(name.to_string()).size(11.5).color(p.text_muted)].spacing(5).align_y(Alignment::Center))
        })
        .wrap()
        .vertical_spacing(6)
        .into()
}

/// A rounded bar filling `share` of its track.
fn strip<'a>(share: f32, color: Color, p: ChartPalette) -> Element<'a, ResultMsg> {
    let part = (share.clamp(0.0, 1.0) * 1000.0) as u16;
    let mut line = row![];
    if part > 0 {
        line = line.push(container(Space::new()).width(Length::FillPortion(part)).height(8).style(move |_| filled(color, 4.0)));
    }
    if part < 1000 {
        line = line.push(Space::new().width(Length::FillPortion(1000 - part)));
    }
    container(line).width(Length::Fill).height(8).style(move |_| filled(with_alpha(p.text, 0.06), 4.0)).into()
}

/// A bar from the middle of its track: right for a gain, left for a loss.
fn signed_strip<'a>(share: f64, color: Color, p: ChartPalette) -> Element<'a, ResultMsg> {
    let part = (share.abs().min(1.0) * 1000.0) as u16;
    let bar = |n: u16| container(Space::new()).width(Length::FillPortion(n.max(1))).height(6).style(move |_| filled(color, 3.0));
    let gap = |n: u16| Space::new().width(Length::FillPortion(n.max(1)));
    let line = if share >= 0.0 { row![gap(1000), bar(part), gap(1000 - part)] } else { row![gap(1000 - part), bar(part), gap(1000)] };
    container(line).width(Length::Fill).height(6).style(move |_| filled(with_alpha(p.text, 0.07), 3.0)).into()
}
