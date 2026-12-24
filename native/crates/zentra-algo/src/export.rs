//! Backtest report exporters: a self-contained HTML report, a SpreadsheetML 2003 workbook and a
//! native XLSX workbook. All text is escaped. Writing the file is the caller's job.

use serde_json::Value;
use zentra_trading::paper::{civil_from_days, to_fixed};

use crate::compare::Point;
use crate::properties::StrategyProps;
use crate::reconcile::Direction;
use crate::report::{BacktestReport, DurationSide, PerfSide, TradeSide};
use crate::script::Inputs;
use crate::sweep::RunFigures;

#[derive(Debug, Clone)]
pub struct SweepRow {
    pub symbol: String,
    pub timeframe: String,
    pub inputs: Inputs,
    pub figures: RunFigures,
}

#[derive(Debug, Clone)]
pub struct ExportPayload {
    pub strategy_name: String,
    pub symbol: String,
    pub timeframe: String,
    pub from: i64,
    pub to: i64,
    pub report: BacktestReport,
    pub props: StrategyProps,
    pub costs: f64,
    /// In the order the script declares them.
    pub inputs: Vec<(String, Value)>,
    pub swept_keys: Vec<String>,
    pub sweep_runs: Vec<SweepRow>,
}

/// One strategy's best run on one market.
#[derive(Debug, Clone)]
pub struct CompareRow {
    pub strategy: String,
    pub symbol: String,
    pub timeframe: String,
    pub figures: RunFigures,
    pub capital: f64,
    /// The out-of-sample check's verdict, when the run had one.
    pub check: Option<String>,
}

#[derive(Debug, Clone)]
pub struct ComparisonPayload {
    pub from: i64,
    pub to: i64,
    pub rows: Vec<CompareRow>,
    /// The best run of each strategy, in pick order.
    pub reports: Vec<ExportPayload>,
}

#[derive(Clone)]
enum Cell {
    Text(String),
    Num(f64),
    Empty,
}

impl From<&str> for Cell {
    fn from(v: &str) -> Self {
        Cell::Text(v.into())
    }
}
impl From<String> for Cell {
    fn from(v: String) -> Self {
        Cell::Text(v)
    }
}
impl From<f64> for Cell {
    fn from(v: f64) -> Self {
        Cell::Num(if v == 0.0 { 0.0 } else { v })
    }
}
impl From<Option<f64>> for Cell {
    fn from(v: Option<f64>) -> Self {
        v.map_or(Cell::Empty, Cell::from)
    }
}
impl From<usize> for Cell {
    fn from(v: usize) -> Self {
        Cell::Num(v as f64)
    }
}
impl From<u32> for Cell {
    fn from(v: u32) -> Self {
        Cell::Num(f64::from(v))
    }
}

struct Sheet {
    name: String,
    rows: Vec<Vec<Cell>>,
}

/// Escapes markup, dropping the control characters XML cannot hold.
fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            '\t' | '\n' | '\r' => out.push(c),
            c if c < ' ' || c == '\u{fffe}' || c == '\u{ffff}' => {}
            c => out.push(c),
        }
    }
    out
}

fn iso_date_time(t: i64) -> String {
    let (y, m, d) = civil_from_days(t.div_euclid(86_400_000));
    let s = t.rem_euclid(86_400_000) / 1000;
    format!("{y:04}-{m:02}-{d:02} {:02}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
}

fn iso_date(t: i64) -> String {
    iso_date_time(t)[..10].into()
}

fn round_to(v: f64, digits: u32) -> f64 {
    to_fixed(v, digits).parse().unwrap_or(v)
}

fn num2(v: f64) -> f64 {
    (v * 100.0 + 0.5).floor() / 100.0
}

/// `v` to two decimals as the en-US money format rounds it: halves of the shortest decimal form
/// go away from zero, so 1.005 reads 1.01.
fn cents(v: f64) -> String {
    if !v.is_finite() {
        return to_fixed(v, 2);
    }
    let text = format!("{v}");
    let (int, frac) = text.split_once('.').unwrap_or((&text, ""));
    let mut digits: Vec<u8> = int.bytes().chain(frac.bytes().chain(std::iter::repeat(b'0')).take(2)).collect();
    if frac.as_bytes().get(2).is_some_and(|&d| d >= b'5') {
        let mut i = digits.len();
        loop {
            if i == 0 {
                digits.insert(0, b'1');
                break;
            }
            i -= 1;
            if digits[i] == b'9' {
                digits[i] = b'0';
            } else {
                digits[i] += 1;
                break;
            }
        }
    }
    let mut out = String::from_utf8_lossy(&digits).into_owned();
    out.insert(out.len() - 2, '.');
    out
}

fn fmt_usd(v: f64, signed: bool) -> String {
    let fixed = cents(v.abs());
    let (int, frac) = fixed.split_once('.').unwrap_or((&fixed, "00"));
    let mut grouped = String::new();
    for (i, c) in int.chars().enumerate() {
        if i > 0 && (int.len() - i) % 3 == 0 {
            grouped.push(',');
        }
        grouped.push(c);
    }
    let sign = if v > 0.0 && signed { "+" } else if v < 0.0 { "-" } else { "" };
    format!("{sign}{grouped}.{frac} USD")
}

/// A number as the exports have always written it: exponents from 1e21 up and under 1e-6.
fn num_text(v: f64) -> String {
    if v != 0.0 && v.is_finite() && !(1e-6..1e21).contains(&v.abs()) {
        let e = format!("{v:e}");
        return if e.contains("e-") { e } else { e.replace('e', "e+") };
    }
    v.to_string()
}

fn fmt_pct(v: Option<f64>) -> String {
    v.map_or_else(|| "—".into(), |v| format!("{}%", to_fixed(v * 100.0, 2)))
}

fn fmt_num(v: Option<f64>, digits: u32) -> String {
    v.filter(|v| v.is_finite()).map_or_else(|| "—".into(), |v| to_fixed(v, digits))
}

fn value_text(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Number(n) => n.as_f64().map_or_else(|| n.to_string(), num_text),
        v => v.to_string(),
    }
}

fn value_cell(v: Option<&Value>) -> Cell {
    match v {
        None => Cell::Empty,
        Some(Value::Number(n)) => Cell::from(n.as_f64()),
        Some(v) => Cell::Text(value_text(v)),
    }
}

/// Excel's sheet names: at most 31 characters, without `\ / * ? : [ ]`.
fn sheet_name(name: &str) -> String {
    let cleaned: String = name.chars().map(|c| if "\\/*?:[]".contains(c) { ' ' } else { c }).collect();
    let cut: String = cleaned.trim().chars().take(31).collect();
    if cut.is_empty() { "Sheet".into() } else { cut }
}

fn row(cells: &[&str]) -> Vec<Cell> {
    cells.iter().map(|&c| c.into()).collect()
}

fn sheets(p: &ExportPayload, with_sweep: bool) -> Vec<Sheet> {
    let report = &p.report;
    let a = &report.analytics;
    let perf = [&a.performance.all, &a.performance.long, &a.performance.short];
    let trades = [&a.trades_analysis.all, &a.trades_analysis.long, &a.trades_analysis.short];
    let durations = [&a.duration.all, &a.duration.long, &a.duration.short];
    let (pa, ta) = (perf[0], trades[0]);
    let pair = |k: &str, v: Cell| vec![Cell::from(k), v];

    let mut summary = vec![
        row(&["Field", "Value"]),
        pair("Strategy", p.strategy_name.clone().into()),
        pair("Symbol", p.symbol.clone().into()),
        pair("Timeframe", p.timeframe.clone().into()),
        pair("Period From", iso_date(p.from).into()),
        pair("Period To", iso_date(p.to).into()),
        pair("Initial Capital (USD)", num2(p.props.capital).into()),
        pair("Net Profit (USD)", num2(pa.net_profit).into()),
        pair("Net Profit (%)", num2(report.net_pct * 100.0).into()),
        pair("Gross Profit (USD)", num2(pa.gross_profit).into()),
        pair("Gross Loss (USD)", num2(pa.gross_loss).into()),
        pair("Profit Factor", pa.profit_factor.map(|v| round_to(v, 3)).into()),
        pair("Total Closed Trades", ta.closed.into()),
        pair("Winning Trades", ta.wins.into()),
        pair("Losing Trades", ta.losses.into()),
        pair("Breakeven Trades", ta.breakeven.into()),
        pair("Win Rate (%)", ta.win_rate.map(|v| num2(v * 100.0)).into()),
        pair("Max Drawdown (USD)", num2(pa.max_drawdown).into()),
        pair("Max Drawdown (%)", num2(pa.max_drawdown_pct * 100.0).into()),
        pair("Sharpe Ratio", round_to(pa.sharpe, 3).into()),
        pair("Sortino Ratio", round_to(pa.sortino, 3).into()),
        pair("Calmar Ratio", round_to(pa.calmar, 3).into()),
        pair("Total Commission (USD)", num2(p.costs).into()),
        pair("Leverage", format!("1:{}", num_text(p.props.leverage)).into()),
        pair("Pyramiding", p.props.pyramiding.into()),
    ];
    summary.extend(p.inputs.iter().map(|(k, v)| vec![Cell::from(format!("Input: {k}")), value_cell(Some(v))]));

    let mut breakdown = vec![row(&["Metric", "All", "Long", "Short"])];
    let mut p_row = |name: &str, f: &dyn Fn(&PerfSide) -> Cell| breakdown.push([Cell::from(name)].into_iter().chain(perf.iter().map(|s| f(s))).collect());
    p_row("Net Profit (USD)", &|s| num2(s.net_profit).into());
    p_row("CAGR (%)", &|s| s.cagr.map(|v| num2(v * 100.0)).into());
    p_row("Gross Profit (USD)", &|s| num2(s.gross_profit).into());
    p_row("Gross Loss (USD)", &|s| num2(s.gross_loss).into());
    p_row("Profit Factor", &|s| s.profit_factor.map(|v| round_to(v, 3)).into());
    p_row("Average P&L per Day (USD)", &|s| num2(s.avg_pnl_per_day).into());
    p_row("Average P&L per Week (USD)", &|s| num2(s.avg_pnl_per_week).into());
    let mut t_row = |name: &str, f: &dyn Fn(&TradeSide) -> Cell| breakdown.push([Cell::from(name)].into_iter().chain(trades.iter().map(|s| f(s))).collect());
    t_row("Closed Trades", &|s| s.closed.into());
    t_row("Winning Trades", &|s| s.wins.into());
    t_row("Losing Trades", &|s| s.losses.into());
    t_row("Breakeven Trades", &|s| s.breakeven.into());
    t_row("Win Rate (%)", &|s| s.win_rate.map(|v| num2(v * 100.0)).into());
    t_row("Avg P&L (USD)", &|s| s.avg_pnl.map(num2).into());
    t_row("Avg Winning Trade (USD)", &|s| s.avg_win.map(num2).into());
    t_row("Avg Losing Trade (USD)", &|s| s.avg_loss.map(num2).into());
    t_row("Largest Winning Trade (USD)", &|s| s.largest_win.map(num2).into());
    t_row("Largest Losing Trade (USD)", &|s| s.largest_loss.map(num2).into());
    let mut d_row = |name: &str, f: &dyn Fn(&DurationSide) -> Cell| breakdown.push([Cell::from(name)].into_iter().chain(durations.iter().map(|s| f(s))).collect());
    d_row("Avg Trade Duration (bars)", &|s| num2(s.avg_duration_bars).into());
    d_row("Avg Winning Duration (bars)", &|s| num2(s.avg_win_duration_bars).into());
    d_row("Avg Losing Duration (bars)", &|s| num2(s.avg_loss_duration_bars).into());
    d_row("Avg Trades per Day", &|s| num2(s.avg_trades_per_day).into());
    d_row("Avg Trades per Week", &|s| num2(s.avg_trades_per_week).into());
    d_row("Longest Trade (bars)", &|s| s.longest_trade_bars.into());
    d_row("Shortest Trade (bars)", &|s| s.shortest_trade_bars.into());
    d_row("Longest Winning Streak (bars)", &|s| s.longest_win_streak_bars.into());
    d_row("Longest Losing Streak (bars)", &|s| s.longest_loss_streak_bars.into());

    let mut log = vec![row(&["Trade #", "Side", "Entry Time (UTC)", "Entry Price", "Exit Time (UTC)", "Exit Price", "Exit Reason", "Size", "Bars Held", "Net P&L (USD)", "MFE (USD)", "MAE (USD)", "Commission (USD)", "Cumulative P&L (USD)"])];
    log.extend(a.trade_details.iter().map(|t| {
        vec![
            t.num.into(),
            side(t.side).into(),
            iso_date_time(t.opened_at).into(),
            t.entry.into(),
            iso_date_time(t.closed_at).into(),
            t.exit.into(),
            t.reason.to_uppercase().into(),
            t.volume.into(),
            t.bars.into(),
            num2(t.net).into(),
            num2(t.mfe).into(),
            num2(t.mae).into(),
            num2(t.commission).into(),
            num2(t.cum_net).into(),
        ]
    }));

    let mut curve = vec![row(&["Time (UTC)", "Net P&L (USD)", "Drawdown (USD)"])];
    curve.extend(report.equity.iter().enumerate().map(|(i, pt)| {
        vec![Cell::from(iso_date_time(pt.x as i64)), num2(pt.y).into(), num2(report.drawdown.get(i).map_or(0.0, |d| d.y)).into()]
    }));

    let mut out: Vec<Sheet> = [("Summary", summary), ("Breakdown", breakdown), ("Trades Log", log), ("Equity Curve", curve)]
        .into_iter()
        .map(|(name, rows)| Sheet { name: name.into(), rows })
        .collect();

    if with_sweep && p.sweep_runs.len() > 1 {
        let mut head = row(&["#", "Symbol", "Timeframe"]);
        head.extend(p.swept_keys.iter().map(|k| Cell::from(k.as_str())));
        head.extend(row(&["Net P&L (USD)", "Profit Factor", "Win Rate (%)", "Max Drawdown (USD)", "Trades"]));
        let mut rows = vec![head];
        rows.extend(p.sweep_runs.iter().enumerate().map(|(i, r)| {
            let mut cells = vec![Cell::from(i + 1), r.symbol.clone().into(), r.timeframe.clone().into()];
            cells.extend(p.swept_keys.iter().map(|k| value_cell(r.inputs.get(k))));
            let f = &r.figures;
            cells.extend([num2(f.net).into(), f.profit_factor.map(|v| round_to(v, 3)).into(), f.win_rate.map(|v| num2(v * 100.0)).into(), num2(f.max_drawdown).into(), f.trades.into()]);
            cells
        }));
        out.push(Sheet { name: "Sweep Runs".into(), rows });
    }
    out
}

fn side(d: Direction) -> &'static str {
    if d == Direction::Long { "long" } else { "short" }
}

fn pct_of(v: f64, capital: f64) -> Option<f64> {
    (capital > 0.0).then(|| num2(v / capital * 100.0))
}

fn comparison_sheets(c: &ComparisonPayload) -> Vec<Sheet> {
    let mut rows = vec![row(&["Strategy", "Symbol", "Timeframe", "Net P&L (USD)", "Net P&L (%)", "Profit Factor", "Win Rate (%)", "Max Drawdown (%)", "Trades", "In-sample Net (USD)", "Out-of-sample Net (USD)", "Check"])];
    rows.extend(c.rows.iter().map(|r| {
        let f = &r.figures;
        vec![
            r.strategy.clone().into(),
            r.symbol.clone().into(),
            r.timeframe.clone().into(),
            num2(f.net).into(),
            pct_of(f.net, r.capital).into(),
            f.profit_factor.map(|v| round_to(v, 3)).into(),
            f.win_rate.map(|v| num2(v * 100.0)).into(),
            pct_of(f.max_drawdown, r.capital).into(),
            f.trades.into(),
            f.split.as_ref().map(|s| num2(s.is.net)).into(),
            f.split.as_ref().map(|s| num2(s.oos.net)).into(),
            r.check.clone().unwrap_or_default().into(),
        ]
    }));
    let mut out = vec![Sheet { name: "Comparison".into(), rows }];
    // The number keeps names unique once the 31-character limit cuts them.
    for (i, p) in c.reports.iter().enumerate() {
        out.extend(sheets(p, false).into_iter().map(|s| Sheet { name: format!("{} {} · {}", i + 1, s.name, p.strategy_name), rows: s.rows }));
    }
    out
}

fn comparison_title(c: &ComparisonPayload) -> String {
    format!("Comparison of {}", c.reports.iter().map(|p| p.strategy_name.as_str()).collect::<Vec<_>>().join(", "))
}

/// `created` is the wall clock, for the document properties.
pub fn backtest_xml(p: &ExportPayload, created: i64) -> String {
    sheets_xml(&format!("{} — {} {}", p.strategy_name, p.symbol, p.timeframe), &sheets(p, true), created)
}

pub fn comparison_xml(c: &ComparisonPayload, created: i64) -> String {
    sheets_xml(&comparison_title(c), &comparison_sheets(c), created)
}

fn sheets_xml(title: &str, sheets: &[Sheet], created: i64) -> String {
    let render = |sheet: &Sheet| {
        let rows: Vec<String> = sheet
            .rows
            .iter()
            .enumerate()
            .map(|(r, cells)| {
                let style = if r == 0 { " ss:StyleID=\"hdr\"" } else { "" };
                let cells: String = cells
                    .iter()
                    .map(|cell| {
                        let (kind, data) = match cell {
                            Cell::Num(n) if n.is_finite() => ("Number", num_text(*n)),
                            Cell::Num(n) => ("String", n.to_string()),
                            Cell::Text(t) => ("String", escape(t)),
                            Cell::Empty => ("String", String::new()),
                        };
                        format!("<Cell{style}><Data ss:Type=\"{kind}\">{data}</Data></Cell>")
                    })
                    .collect();
                format!("<Row>{cells}</Row>")
            })
            .collect();
        format!("<Worksheet ss:Name=\"{}\"><Table>\n{}\n</Table></Worksheet>", escape(&sheet_name(&sheet.name)), rows.join("\n"))
    };
    let created = iso_date_time(created).replace(' ', "T");
    let mut out = vec![
        r#"<?xml version="1.0" encoding="UTF-8"?>"#.to_string(),
        r#"<?mso-application progid="Excel.Sheet"?>"#.into(),
        r#"<Workbook xmlns="urn:schemas-microsoft-com:office:spreadsheet""#.into(),
        r#" xmlns:o="urn:schemas-microsoft-com:office:office""#.into(),
        r#" xmlns:x="urn:schemas-microsoft-com:office:excel""#.into(),
        r#" xmlns:ss="urn:schemas-microsoft-com:office:spreadsheet">"#.into(),
        r#"<DocumentProperties xmlns="urn:schemas-microsoft-com:office:office">"#.into(),
        format!("<Title>{}</Title>", escape(title)),
        format!("<Created>{created}Z</Created>"),
        "</DocumentProperties>".into(),
        "<Styles>".into(),
        r#"<Style ss:ID="Default" ss:Name="Normal"><Font ss:FontName="Calibri" ss:Size="11"/></Style>"#.into(),
        r##"<Style ss:ID="hdr"><Font ss:FontName="Calibri" ss:Size="11" ss:Bold="1"/><Interior ss:Color="#E6ECF5" ss:Pattern="Solid"/></Style>"##.into(),
        "</Styles>".into(),
    ];
    out.extend(sheets.iter().map(render));
    out.push("</Workbook>".into());
    out.join("\n")
}

fn crc32(bytes: &[u8]) -> u32 {
    !bytes.iter().fold(!0u32, |crc, &b| (0..8).fold(crc ^ u32::from(b), |c, _| (c >> 1) ^ (0xedb8_8320 & 0u32.wrapping_sub(c & 1))))
}

/// A ZIP archive of stored (uncompressed) entries.
fn zip(entries: &[(String, String)]) -> Vec<u8> {
    let (mut out, mut central) = (Vec::new(), Vec::new());
    let u16le = |v: &mut Vec<u8>, n: usize| v.extend_from_slice(&(n as u16).to_le_bytes());
    let u32le = |v: &mut Vec<u8>, n: u32| v.extend_from_slice(&n.to_le_bytes());
    for (path, data) in entries {
        let offset = out.len() as u32;
        let (crc, size) = (crc32(data.as_bytes()), data.len() as u32);
        u32le(&mut out, 0x0403_4b50);
        for n in [20, 0, 0, 0, 0] {
            u16le(&mut out, n);
        }
        for n in [crc, size, size] {
            u32le(&mut out, n);
        }
        u16le(&mut out, path.len());
        u16le(&mut out, 0);
        out.extend_from_slice(path.as_bytes());
        out.extend_from_slice(data.as_bytes());

        u32le(&mut central, 0x0201_4b50);
        for n in [20, 20, 0, 0, 0, 0] {
            u16le(&mut central, n);
        }
        for n in [crc, size, size] {
            u32le(&mut central, n);
        }
        u16le(&mut central, path.len());
        for n in [0, 0, 0, 0] {
            u16le(&mut central, n);
        }
        u32le(&mut central, 0);
        u32le(&mut central, offset);
        central.extend_from_slice(path.as_bytes());
    }
    let (offset, size) = (out.len() as u32, central.len() as u32);
    out.append(&mut central);
    u32le(&mut out, 0x0605_4b50);
    for n in [0, 0, entries.len(), entries.len()] {
        u16le(&mut out, n);
    }
    u32le(&mut out, size);
    u32le(&mut out, offset);
    u16le(&mut out, 0);
    out
}

fn column(index: usize) -> String {
    let mut n = index + 1;
    let mut s = Vec::new();
    while n > 0 {
        s.push(char::from(b'A' + ((n - 1) % 26) as u8));
        n = (n - 1) / 26;
    }
    s.iter().rev().collect()
}

const XML_HEAD: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#;
const MAIN_NS: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
const REL_NS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const PACKAGE_NS: &str = "http://schemas.openxmlformats.org/package/2006";

fn worksheet_xml(sheet: &Sheet) -> String {
    let rows: String = sheet
        .rows
        .iter()
        .enumerate()
        .map(|(r, cells)| {
            let n = r + 1;
            let style = if r == 0 { " s=\"1\"" } else { "" };
            let cells: String = cells
                .iter()
                .enumerate()
                .map(|(c, cell)| {
                    let at = format!("{}{n}", column(c));
                    let text = match cell {
                        Cell::Num(v) if v.is_finite() => return format!("<c r=\"{at}\"{style}><v>{}</v></c>", num_text(*v)),
                        Cell::Num(v) => v.to_string(),
                        Cell::Text(t) if !t.is_empty() => escape(t),
                        _ => return String::new(),
                    };
                    format!("<c r=\"{at}\" t=\"inlineStr\"{style}><is><t>{text}</t></is></c>")
                })
                .collect();
            format!("<row r=\"{n}\">{cells}</row>")
        })
        .collect();
    format!("{XML_HEAD}<worksheet xmlns=\"{MAIN_NS}\"><sheetData>{rows}</sheetData></worksheet>")
}

pub fn backtest_xlsx(p: &ExportPayload) -> Vec<u8> {
    sheets_xlsx(&sheets(p, true))
}

pub fn comparison_xlsx(c: &ComparisonPayload) -> Vec<u8> {
    sheets_xlsx(&comparison_sheets(c))
}

fn sheets_xlsx(sheets: &[Sheet]) -> Vec<u8> {
    let each = |f: &dyn Fn(usize, &Sheet) -> String| sheets.iter().enumerate().map(|(i, s)| f(i + 1, s)).collect::<String>();
    let content_types = format!(
        "{XML_HEAD}<Types xmlns=\"{PACKAGE_NS}/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"xml\" ContentType=\"application/xml\"/><Override PartName=\"/xl/workbook.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml\"/><Override PartName=\"/xl/styles.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml\"/>{}</Types>",
        each(&|n, _| format!("<Override PartName=\"/xl/worksheets/sheet{n}.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml\"/>"))
    );
    let root_rels = format!("{XML_HEAD}<Relationships xmlns=\"{PACKAGE_NS}/relationships\"><Relationship Id=\"rId1\" Type=\"{REL_NS}/officeDocument\" Target=\"xl/workbook.xml\"/></Relationships>");
    let workbook = format!(
        "{XML_HEAD}<workbook xmlns=\"{MAIN_NS}\" xmlns:r=\"{REL_NS}\"><sheets>{}</sheets></workbook>",
        each(&|n, s| format!("<sheet name=\"{}\" sheetId=\"{n}\" r:id=\"rId{n}\"/>", escape(&sheet_name(&s.name))))
    );
    let workbook_rels = format!(
        "{XML_HEAD}<Relationships xmlns=\"{PACKAGE_NS}/relationships\">{}<Relationship Id=\"rId{}\" Type=\"{REL_NS}/styles\" Target=\"styles.xml\"/></Relationships>",
        each(&|n, _| format!("<Relationship Id=\"rId{n}\" Type=\"{REL_NS}/worksheet\" Target=\"worksheets/sheet{n}.xml\"/>")),
        sheets.len() + 1
    );
    let styles = format!(
        "{XML_HEAD}<styleSheet xmlns=\"{MAIN_NS}\"><fonts count=\"2\"><font><sz val=\"11\"/><name val=\"Calibri\"/></font><font><b/><sz val=\"11\"/><name val=\"Calibri\"/></font></fonts><fills count=\"3\"><fill><patternFill patternType=\"none\"/></fill><fill><patternFill patternType=\"gray125\"/></fill><fill><patternFill patternType=\"solid\"><fgColor rgb=\"FFE6ECF5\"/></patternFill></fill></fills><borders count=\"1\"><border/></borders><cellStyleXfs count=\"1\"><xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"0\"/></cellStyleXfs><cellXfs count=\"2\"><xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"0\" xfId=\"0\"/><xf numFmtId=\"0\" fontId=\"1\" fillId=\"2\" borderId=\"0\" xfId=\"0\" applyFont=\"1\" applyFill=\"1\"/></cellXfs></styleSheet>"
    );
    let mut entries = vec![
        ("[Content_Types].xml".to_string(), content_types),
        ("_rels/.rels".into(), root_rels),
        ("xl/workbook.xml".into(), workbook),
        ("xl/_rels/workbook.xml.rels".into(), workbook_rels),
        ("xl/styles.xml".into(), styles),
    ];
    entries.extend(sheets.iter().enumerate().map(|(i, s)| (format!("xl/worksheets/sheet{}.xml", i + 1), worksheet_xml(s))));
    zip(&entries)
}

fn equity_svg(points: &[Point]) -> String {
    if points.len() < 2 {
        return "<div class=\"empty\">No equity curve data.</div>".into();
    }
    let (w, h, pad_l, pad_r, pad_t, pad_b) = (900.0, 210.0, 12.0, 54.0, 14.0, 22.0);
    let (cw, ch) = (w - pad_l - pad_r, h - pad_t - pad_b);
    let mut min = points.iter().map(|p| p.y).fold(0.0, f64::min);
    let mut max = points.iter().map(|p| p.y).fold(0.0, f64::max);
    let span = f64::max(10.0, max - min);
    min -= span * 0.08;
    max += span * 0.08;
    let x_of = |i: usize| pad_l + i as f64 / (points.len() - 1) as f64 * cw;
    let y_of = |v: f64| pad_t + ch - (v - min) / (max - min) * ch;
    let y0 = y_of(0.0);
    let at = |v: f64| to_fixed(v, 1);
    let coords: Vec<String> = points.iter().enumerate().map(|(i, p)| format!("{},{}", at(x_of(i)), at(y_of(p.y)))).collect();
    let coords = coords.join(" ");
    let area = format!("{pad_l},{y} {coords} {},{y}", at(pad_l + cw), y = at(y0));
    let ticks: String = [0.0, 0.25, 0.5, 0.75, 1.0]
        .iter()
        .map(|t| {
            let v = min + (max - min) * t;
            let y = y_of(v);
            format!(
                "<line x1=\"{pad_l}\" y1=\"{a}\" x2=\"{}\" y2=\"{a}\" stroke=\"#2a2b30\" stroke-width=\"1\"/><text x=\"{}\" y=\"{}\" fill=\"#868a96\" font-size=\"11\">{}</text>",
                pad_l + cw,
                pad_l + cw + 6.0,
                at(y + 3.0),
                (v + 0.5).floor(),
                a = at(y),
            )
        })
        .collect();
    format!(
        "<svg viewBox=\"0 0 {w} {h}\" width=\"100%\" height=\"{h}\" xmlns=\"http://www.w3.org/2000/svg\">\n<defs>\n  <clipPath id=\"clipPos\"><rect x=\"{pad_l}\" y=\"{pad_t}\" width=\"{cw}\" height=\"{}\"/></clipPath>\n  <clipPath id=\"clipNeg\"><rect x=\"{pad_l}\" y=\"{y0}\" width=\"{cw}\" height=\"{}\"/></clipPath>\n</defs>\n{ticks}\n<polygon points=\"{area}\" fill=\"#089981\" fill-opacity=\"0.22\" clip-path=\"url(#clipPos)\"/>\n<polyline points=\"{coords}\" fill=\"none\" stroke=\"#089981\" stroke-width=\"1.8\" clip-path=\"url(#clipPos)\"/>\n<polygon points=\"{area}\" fill=\"#f23645\" fill-opacity=\"0.25\" clip-path=\"url(#clipNeg)\"/>\n<polyline points=\"{coords}\" fill=\"none\" stroke=\"#f23645\" stroke-width=\"1.8\" clip-path=\"url(#clipNeg)\"/>\n</svg>",
        f64::max(0.0, y0 - pad_t),
        f64::max(0.0, pad_t + ch - y0)
    )
}

fn tone(v: f64) -> &'static str {
    if v >= 0.0 { "pos" } else { "neg" }
}

fn td(text: &str) -> String {
    format!("<td>{}</td>", escape(text))
}

fn sections(p: &ExportPayload) -> String {
    let report = &p.report;
    let a = &report.analytics;
    let (pa, pl, ps) = (&a.performance.all, &a.performance.long, &a.performance.short);
    let (ta, tl, ts) = (&a.trades_analysis.all, &a.trades_analysis.long, &a.trades_analysis.short);
    let (da, dl, ds) = (&a.duration.all, &a.duration.long, &a.duration.short);
    let metric = |name: &str, all: String, long: String, short: String| format!("<tr><td class=\"m\">{}</td>{}{}{}</tr>", escape(name), td(&all), td(&long), td(&short));
    let perf = |name: &str, f: &dyn Fn(&PerfSide) -> String| metric(name, f(pa), f(pl), f(ps));
    let trade = |name: &str, f: &dyn Fn(&TradeSide) -> String| metric(name, f(ta), f(tl), f(ts));
    let duration = |name: &str, f: &dyn Fn(&DurationSide) -> String| metric(name, f(da), f(dl), f(ds));
    let opt_usd = |v: Option<f64>| v.map_or_else(|| "—".into(), |v| fmt_usd(v, false));
    let metrics = [
        perf("Net Profit", &|s| fmt_usd(s.net_profit, true)),
        perf("CAGR", &|s| fmt_pct(s.cagr)),
        perf("Gross Profit", &|s| fmt_usd(s.gross_profit, false)),
        perf("Gross Loss", &|s| fmt_usd(s.gross_loss, false)),
        perf("Profit Factor", &|s| fmt_num(s.profit_factor, 3)),
        perf("Average P&L per Day", &|s| fmt_usd(s.avg_pnl_per_day, false)),
        perf("Average P&L per Week", &|s| fmt_usd(s.avg_pnl_per_week, false)),
        metric("Calmar / Sharpe / Sortino", format!("{} / {} / {}", fmt_num(Some(pa.calmar), 3), fmt_num(Some(pa.sharpe), 3), fmt_num(Some(pa.sortino), 3)), "—".into(), "—".into()),
        trade("Closed / Wins / Losses", &|s| format!("{} / {} / {}", s.closed, s.wins, s.losses)),
        trade("Win Rate", &|s| fmt_pct(s.win_rate)),
        trade("Avg Winning Trade", &|s| opt_usd(s.avg_win)),
        trade("Avg Losing Trade", &|s| opt_usd(s.avg_loss)),
        duration("Avg Trade Duration (bars)", &|s| fmt_num(Some(s.avg_duration_bars), 2)),
        duration("Longest / Shortest Trade (bars)", &|s| format!("{} / {}", s.longest_trade_bars, s.shortest_trade_bars)),
    ]
    .join("\n        ");

    let trades: String = a
        .trade_details
        .iter()
        .map(|t| {
            format!(
                "<tr><td>{} <span class=\"pill {s}\">{s}</span></td><td>{}<br><b>{}</b></td><td>{} {}<br><b>{}</b></td><td>{}</td><td class=\"{}\">{}</td>{}{}{}</tr>",
                t.num,
                iso_date_time(t.opened_at),
                num_text(t.entry),
                iso_date_time(t.closed_at),
                escape(&t.reason.to_uppercase()),
                num_text(t.exit),
                num_text(t.volume),
                tone(t.net),
                fmt_usd(t.net, true),
                td(&fmt_usd(t.mfe, false)),
                td(&fmt_usd(t.mae, false)),
                td(&fmt_usd(t.cum_net, true)),
                s = side(t.side),
            )
        })
        .collect();

    let sweep = if p.sweep_runs.len() > 1 {
        let heads: String = p.swept_keys.iter().map(|k| format!("<th>{}</th>", escape(k))).collect();
        let rows: String = p
            .sweep_runs
            .iter()
            .enumerate()
            .map(|(i, r)| {
                let f = &r.figures;
                let inputs: String = p.swept_keys.iter().map(|k| td(&r.inputs.get(k).map_or_else(String::new, value_text))).collect();
                format!(
                    "<tr><td>{}</td>{}{}{inputs}<td class=\"{}\">{}</td>{}{}{}<td>{}</td></tr>",
                    i + 1,
                    td(&r.symbol),
                    td(&r.timeframe),
                    tone(f.net),
                    fmt_usd(f.net, true),
                    td(&fmt_num(f.profit_factor, 2)),
                    td(&fmt_pct(f.win_rate)),
                    td(&fmt_usd(-f.max_drawdown, false)),
                    f.trades
                )
            })
            .collect();
        format!(
            "<section class=\"card\"><h2>Sweep Runs ({})</h2><table><thead><tr><th>#</th><th>Symbol</th><th>TF</th>{heads}<th>Net P&amp;L</th><th>PF</th><th>Win Rate</th><th>Max DD</th><th>Trades</th></tr></thead><tbody>{rows}</tbody></table></section>",
            p.sweep_runs.len()
        )
    } else {
        String::new()
    };

    let kpi = |label: &str, class: &str, value: String| {
        let class = if class.is_empty() { String::new() } else { format!(" class=\"{class}\"") };
        format!("<div class=\"kpi\"><label>{label}</label><strong{class}>{}</strong></div>", escape(&value))
    };
    let kpis = [
        kpi("Net Profit", tone(pa.net_profit), fmt_usd(pa.net_profit, true)),
        kpi("Trades", "", ta.closed.to_string()),
        kpi("Win Rate", "", format!("{} ({} | {})", fmt_pct(ta.win_rate), ta.wins, ta.losses)),
        kpi("Max Drawdown", "", format!("{} ({})", fmt_usd(pa.max_drawdown, false), fmt_pct(Some(pa.max_drawdown_pct)))),
        kpi("Profit Factor", tone(pa.profit_factor.unwrap_or(0.0) - 1.0), fmt_num(pa.profit_factor, 3)),
    ]
    .join("\n      ");

    format!(
        "  <section class=\"card\">\n    <h1>{}</h1>\n    <div class=\"sub\">{} · {} · {} to {} · Initial Capital {}</div>\n    <div class=\"kpis\">\n      {kpis}\n    </div>\n  </section>\n  <section class=\"card\">\n    <h2>Equity Curve (Net P&amp;L)</h2>\n    {}\n  </section>\n  <section class=\"card\">\n    <h2>Performance &amp; Trades Analysis</h2>\n    <table>\n      <thead><tr><th>Metric</th><th>All</th><th>Long</th><th>Short</th></tr></thead>\n      <tbody>\n        {metrics}\n      </tbody>\n    </table>\n  </section>\n  {sweep}\n  <section class=\"card\">\n    <h2>Trades Log ({})</h2>\n    <table>\n      <thead><tr><th>Trade #</th><th>Entry</th><th>Exit</th><th>Size</th><th>Net P&amp;L</th><th>MFE</th><th>MAE</th><th>Cumulative P&amp;L</th></tr></thead>\n      <tbody>{}</tbody>\n    </table>\n  </section>",
        escape(&p.strategy_name),
        escape(&p.symbol),
        escape(&p.timeframe),
        iso_date(p.from),
        iso_date(p.to),
        fmt_usd(p.props.capital, false),
        equity_svg(&report.equity),
        a.trade_details.len(),
        if trades.is_empty() { "<tr><td colspan=\"8\" style=\"text-align:center;color:#868a96\">No closed trades.</td></tr>" } else { &trades },
    )
}

pub fn backtest_html(p: &ExportPayload) -> String {
    document(&format!("{} — {} {} Backtest Report", p.strategy_name, p.symbol, p.timeframe), &sections(p))
}

pub fn comparison_html(c: &ComparisonPayload) -> String {
    let pct_cell = |v: f64, capital: f64| pct_of(v, capital).map_or_else(|| "—".into(), |p| format!("{}%", to_fixed(p, 2)));
    let rows: String = c
        .rows
        .iter()
        .map(|r| {
            let f = &r.figures;
            let split = f.split.as_ref().map_or_else(|| "—".into(), |s| format!("{} → {}", fmt_usd(s.is.net, true), fmt_usd(s.oos.net, true)));
            format!(
                "<tr>{}{}<td class=\"{}\">{}</td>{}{}{}{}<td>{}</td>{}{}</tr>",
                td(&r.strategy),
                td(&format!("{} {}", r.symbol, r.timeframe)),
                tone(f.net),
                fmt_usd(f.net, true),
                td(&pct_cell(f.net, r.capital)),
                td(&fmt_num(f.profit_factor, 2)),
                td(&fmt_pct(f.win_rate)),
                td(&pct_cell(f.max_drawdown, r.capital)),
                f.trades,
                td(&split),
                td(r.check.as_deref().unwrap_or("—"))
            )
        })
        .collect();
    let title = comparison_title(c);
    let table = format!(
        "<section class=\"card\">\n    <h1>{}</h1>\n    <div class=\"sub\">{} to {} · best run of each strategy on each market</div>\n    <table>\n      <thead><tr><th>Strategy</th><th>Market</th><th>Net P&amp;L</th><th>Net %</th><th>PF</th><th>Win Rate</th><th>Max DD %</th><th>Trades</th><th>In sample → Out of sample</th><th>Check</th></tr></thead>\n      <tbody>{rows}</tbody>\n    </table>\n  </section>",
        escape(&title),
        iso_date(c.from),
        iso_date(c.to)
    );
    let body: Vec<String> = std::iter::once(table).chain(c.reports.iter().map(sections)).collect();
    document(&title, &body.join("\n"))
}

const STYLE: &str = r#"  :root { color-scheme: dark; }
  body { margin:0; padding:24px; background:#151619; color:#d1d4dc; font:13px/1.45 -apple-system, BlinkMacSystemFont, "Segoe UI", sans-serif; font-variant-numeric:tabular-nums; }
  .wrap { max-width:1120px; margin:0 auto; display:flex; flex-direction:column; gap:16px; }
  .card { background:#1c1d20; border:1px solid #2a2b30; border-radius:10px; padding:16px; }
  h1 { margin:0 0 4px; font-size:18px; color:#f0f3fa; }
  h2 { margin:0 0 10px; font-size:14px; color:#f0f3fa; }
  .sub { color:#868a96; font-size:12px; }
  .kpis { display:grid; grid-template-columns:repeat(5, minmax(0, 1fr)); gap:10px; margin-top:12px; }
  .kpi { background:#151619; border:1px solid #2a2b30; border-radius:8px; padding:10px 12px; }
  .kpi label { display:block; font-size:10.5px; text-transform:uppercase; letter-spacing:.06em; color:#868a96; }
  .kpi strong { display:block; margin-top:4px; font-size:15px; color:#f0f3fa; }
  .pos { color:#089981 !important; font-weight:600; }
  .neg { color:#f23645 !important; font-weight:600; }
  table { width:100%; border-collapse:collapse; font-size:12px; }
  th { text-align:right; padding:7px 8px; color:#868a96; border-bottom:1px solid #2a2b30; font-weight:500; }
  td { text-align:right; padding:7px 8px; border-bottom:1px solid rgba(178,181,190,.08); color:#f0f3fa; }
  th:first-child, td:first-child { text-align:left; }
  td.m { color:#868a96; }
  .pill { display:inline-block; padding:1px 6px; border-radius:4px; font-size:10.5px; }
  .pill.long { background:rgba(8,153,129,.18); color:#089981; }
  .pill.short { background:rgba(242,54,69,.18); color:#f23645; }
  @media print { body { background:#fff; color:#111; } .card, .kpi { background:#fff; border-color:#ddd; } h1, h2, td, .kpi strong { color:#111; } }"#;

fn document(title: &str, body: &str) -> String {
    format!(
        "<!DOCTYPE html>\n<html lang=\"en\">\n<head>\n<meta charset=\"UTF-8\"/>\n<title>{}</title>\n<style>\n{STYLE}\n</style>\n</head>\n<body>\n<div class=\"wrap\">\n{body}\n</div>\n</body>\n</html>",
        escape(title)
    )
}

pub fn comparison_filename(c: &ComparisonPayload, ext: &str) -> String {
    format!("backtest-comparison-{}-strategies-{}_{}.{ext}", c.reports.len(), iso_date(c.from), iso_date(c.to))
}

pub fn export_filename(p: &ExportPayload, ext: &str) -> String {
    let name = if p.strategy_name.is_empty() { "backtest" } else { &p.strategy_name };
    let raw = format!("{name}-{}-{}", p.symbol, p.timeframe).to_lowercase();
    let slug = raw.split(|c: char| !c.is_ascii_lowercase() && !c.is_ascii_digit()).filter(|s| !s.is_empty()).collect::<Vec<_>>().join("-");
    let slug: String = slug.chars().take(60).collect();
    let slug = if slug.is_empty() { "backtest-report" } else { &slug };
    format!("{slug}-{}_{}.{ext}", iso_date(p.from), iso_date(p.to))
}
