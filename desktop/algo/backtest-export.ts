/**
 * Standard Backtest report exporters:
 * - HTML (.html): Self-contained offline report with inline SVG charts and printable tables.
 * - XML  (.xml) : Standard Excel SpreadsheetML 2003 multi-worksheet report.
 * - XLSX (.xlsx): Native multi-sheet Office Open XML workbook (zero external dependencies).
 */
import type { InputValue } from '../../src/plugin';
import type { BacktestReport } from './backtest-report';
import type { StrategyProps } from './properties';
import type { RunFigures } from './sweep';

export interface ExportSweepRow {
    symbol: string;
    timeframe: string;
    inputs: Record<string, InputValue>;
    figures: RunFigures;
}

export interface BacktestExportPayload {
    strategyName: string;
    symbol: string;
    timeframe: string;
    from: number;
    to: number;
    report: BacktestReport;
    props: StrategyProps;
    costs: number;
    inputs: Record<string, InputValue>;
    sweptKeys?: string[];
    sweepRuns?: ExportSweepRow[];
}

/** One strategy's best run on one market, as the comparison lists it. */
export interface ExportCompareRow {
    strategy: string;
    symbol: string;
    timeframe: string;
    figures: RunFigures;
    capital: number;
    /** The out-of-sample check's verdict, when the run had one. */
    check?: string;
}

/** Several strategies tested over the same markets and range. */
export interface ComparisonExportPayload {
    from: number;
    to: number;
    rows: ExportCompareRow[];
    /** The best run of each strategy, in pick order. */
    reports: BacktestExportPayload[];
}

type CellValue = string | number | null | undefined;
interface SheetData {
    name: string;
    rows: CellValue[][];
}

const escXml = (s: string): string =>
    s
        .replace(/&/g, '&amp;')
        .replace(/</g, '&lt;')
        .replace(/>/g, '&gt;')
        .replace(/"/g, '&quot;')
        .replace(/'/g, '&apos;');

const escHtml = (s: string): string =>
    s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;');

const isoDate = (t: number): string => new Date(t).toISOString().slice(0, 10);
const isoDateTime = (t: number): string => new Date(t).toISOString().replace('T', ' ').slice(0, 19);
const num2 = (v: number): number => Math.round(v * 100) / 100;
const fmtUsd = (v: number, signed = false): string =>
    `${v > 0 ? (signed ? '+' : '') : v < 0 ? '-' : ''}${Math.abs(v).toLocaleString('en-US', { minimumFractionDigits: 2, maximumFractionDigits: 2 })} USD`;
const fmtPct = (v: number | null): string => (v === null ? '—' : `${(v * 100).toFixed(2)}%`);
const fmtNum = (v: number | null, digits = 2): string => (v === null || !Number.isFinite(v) ? '—' : v.toFixed(digits));

/** Safe sheet title (max 31 chars, stripped of Excel-disallowed characters). */
function safeSheetName(name: string): string {
    return name.replace(/[\\/*?:[\]]/g, ' ').trim().slice(0, 31) || 'Sheet';
}

function buildSheets(p: BacktestExportPayload): SheetData[] {
    const { report } = p;
    const a = report.analytics;
    const perfAll = a.performance.all;
    const perfLong = a.performance.long;
    const perfShort = a.performance.short;
    const trAll = a.tradesAnalysis.all;
    const trLong = a.tradesAnalysis.long;
    const trShort = a.tradesAnalysis.short;
    const durAll = a.duration.all;
    const durLong = a.duration.long;
    const durShort = a.duration.short;

    const summaryRows: CellValue[][] = [
        ['Field', 'Value'],
        ['Strategy', p.strategyName],
        ['Symbol', p.symbol],
        ['Timeframe', p.timeframe],
        ['Period From', isoDate(p.from)],
        ['Period To', isoDate(p.to)],
        ['Initial Capital (USD)', num2(p.props.capital)],
        ['Net Profit (USD)', num2(perfAll.netProfit)],
        ['Net Profit (%)', num2(report.netPct * 100)],
        ['Gross Profit (USD)', num2(perfAll.grossProfit)],
        ['Gross Loss (USD)', num2(perfAll.grossLoss)],
        ['Profit Factor', perfAll.profitFactor === null ? null : Number(perfAll.profitFactor.toFixed(3))],
        ['Total Closed Trades', trAll.closed],
        ['Winning Trades', trAll.wins],
        ['Losing Trades', trAll.losses],
        ['Breakeven Trades', trAll.breakeven],
        ['Win Rate (%)', trAll.winRate === null ? null : num2(trAll.winRate * 100)],
        ['Max Drawdown (USD)', num2(perfAll.maxDrawdown)],
        ['Max Drawdown (%)', num2(perfAll.maxDrawdownPct * 100)],
        ['Sharpe Ratio', Number(perfAll.sharpe.toFixed(3))],
        ['Sortino Ratio', Number(perfAll.sortino.toFixed(3))],
        ['Calmar Ratio', Number(perfAll.calmar.toFixed(3))],
        ['Total Commission (USD)', num2(p.costs)],
        ['Leverage', `1:${p.props.leverage}`],
        ['Pyramiding', p.props.pyramiding],
        ...Object.entries(p.inputs).map(([k, v]): CellValue[] => [`Input: ${k}`, typeof v === 'number' ? v : String(v)]),
    ];

    const breakdownRows: CellValue[][] = [
        ['Metric', 'All', 'Long', 'Short'],
        ['Net Profit (USD)', num2(perfAll.netProfit), num2(perfLong.netProfit), num2(perfShort.netProfit)],
        ['CAGR (%)', perfAll.cagr === null ? null : num2(perfAll.cagr * 100), perfLong.cagr === null ? null : num2(perfLong.cagr * 100), perfShort.cagr === null ? null : num2(perfShort.cagr * 100)],
        ['Gross Profit (USD)', num2(perfAll.grossProfit), num2(perfLong.grossProfit), num2(perfShort.grossProfit)],
        ['Gross Loss (USD)', num2(perfAll.grossLoss), num2(perfLong.grossLoss), num2(perfShort.grossLoss)],
        ['Profit Factor', perfAll.profitFactor === null ? null : Number(perfAll.profitFactor.toFixed(3)), perfLong.profitFactor === null ? null : Number(perfLong.profitFactor.toFixed(3)), perfShort.profitFactor === null ? null : Number(perfShort.profitFactor.toFixed(3))],
        ['Average P&L per Day (USD)', num2(perfAll.avgPnlPerDay), num2(perfLong.avgPnlPerDay), num2(perfShort.avgPnlPerDay)],
        ['Average P&L per Week (USD)', num2(perfAll.avgPnlPerWeek), num2(perfLong.avgPnlPerWeek), num2(perfShort.avgPnlPerWeek)],
        ['Closed Trades', trAll.closed, trLong.closed, trShort.closed],
        ['Winning Trades', trAll.wins, trLong.wins, trShort.wins],
        ['Losing Trades', trAll.losses, trLong.losses, trShort.losses],
        ['Breakeven Trades', trAll.breakeven, trLong.breakeven, trShort.breakeven],
        ['Win Rate (%)', trAll.winRate === null ? null : num2(trAll.winRate * 100), trLong.winRate === null ? null : num2(trLong.winRate * 100), trShort.winRate === null ? null : num2(trShort.winRate * 100)],
        ['Avg P&L (USD)', trAll.avgPnl === null ? null : num2(trAll.avgPnl), trLong.avgPnl === null ? null : num2(trLong.avgPnl), trShort.avgPnl === null ? null : num2(trShort.avgPnl)],
        ['Avg Winning Trade (USD)', trAll.avgWin === null ? null : num2(trAll.avgWin), trLong.avgWin === null ? null : num2(trLong.avgWin), trShort.avgWin === null ? null : num2(trShort.avgWin)],
        ['Avg Losing Trade (USD)', trAll.avgLoss === null ? null : num2(trAll.avgLoss), trLong.avgLoss === null ? null : num2(trLong.avgLoss), trShort.avgLoss === null ? null : num2(trShort.avgLoss)],
        ['Largest Winning Trade (USD)', trAll.largestWin === null ? null : num2(trAll.largestWin), trLong.largestWin === null ? null : num2(trLong.largestWin), trShort.largestWin === null ? null : num2(trShort.largestWin)],
        ['Largest Losing Trade (USD)', trAll.largestLoss === null ? null : num2(trAll.largestLoss), trLong.largestLoss === null ? null : num2(trLong.largestLoss), trShort.largestLoss === null ? null : num2(trShort.largestLoss)],
        ['Avg Trade Duration (bars)', num2(durAll.avgDurationBars), num2(durLong.avgDurationBars), num2(durShort.avgDurationBars)],
        ['Avg Winning Duration (bars)', num2(durAll.avgWinDurationBars), num2(durLong.avgWinDurationBars), num2(durShort.avgWinDurationBars)],
        ['Avg Losing Duration (bars)', num2(durAll.avgLossDurationBars), num2(durLong.avgLossDurationBars), num2(durShort.avgLossDurationBars)],
        ['Avg Trades per Day', num2(durAll.avgTradesPerDay), num2(durLong.avgTradesPerDay), num2(durShort.avgTradesPerDay)],
        ['Avg Trades per Week', num2(durAll.avgTradesPerWeek), num2(durLong.avgTradesPerWeek), num2(durShort.avgTradesPerWeek)],
        ['Longest Trade (bars)', durAll.longestTradeBars, durLong.longestTradeBars, durShort.longestTradeBars],
        ['Shortest Trade (bars)', durAll.shortestTradeBars, durLong.shortestTradeBars, durShort.shortestTradeBars],
        ['Longest Winning Streak (bars)', durAll.longestWinStreakBars, durLong.longestWinStreakBars, durShort.longestWinStreakBars],
        ['Longest Losing Streak (bars)', durAll.longestLossStreakBars, durLong.longestLossStreakBars, durShort.longestLossStreakBars],
    ];

    const tradesRows: CellValue[][] = [
        ['Trade #', 'Side', 'Entry Time (UTC)', 'Entry Price', 'Exit Time (UTC)', 'Exit Price', 'Exit Reason', 'Size', 'Bars Held', 'Net P&L (USD)', 'MFE (USD)', 'MAE (USD)', 'Commission (USD)', 'Cumulative P&L (USD)'],
        ...a.tradeDetails.map((t): CellValue[] => [
            t.num,
            t.side,
            isoDateTime(t.openedAt),
            t.entry,
            isoDateTime(t.closedAt),
            t.exit,
            t.reason.toUpperCase(),
            t.volume,
            t.bars,
            num2(t.net),
            num2(t.mfe),
            num2(t.mae),
            num2(t.commission),
            num2(t.cumNet),
        ]),
    ];

    const equityRows: CellValue[][] = [
        ['Time (UTC)', 'Net P&L (USD)', 'Drawdown (USD)'],
        ...report.equity.map((pt, i): CellValue[] => [isoDateTime(pt.x), num2(pt.y), num2(report.drawdown[i]?.y ?? 0)]),
    ];

    const sheets: SheetData[] = [
        { name: 'Summary', rows: summaryRows },
        { name: 'Breakdown', rows: breakdownRows },
        { name: 'Trades Log', rows: tradesRows },
        { name: 'Equity Curve', rows: equityRows },
    ];

    if (p.sweepRuns && p.sweepRuns.length > 1) {
        const keys = p.sweptKeys ?? [];
        const sweepRows: CellValue[][] = [
            ['#', 'Symbol', 'Timeframe', ...keys, 'Net P&L (USD)', 'Profit Factor', 'Win Rate (%)', 'Max Drawdown (USD)', 'Trades'],
            ...p.sweepRuns.map((r, idx): CellValue[] => [
                idx + 1,
                r.symbol,
                r.timeframe,
                ...keys.map((k) => {
                    const v = r.inputs[k];
                    return typeof v === 'number' ? v : v === undefined ? '' : String(v);
                }),
                num2(r.figures.net),
                r.figures.profitFactor === null ? null : Number(r.figures.profitFactor.toFixed(3)),
                r.figures.winRate === null ? null : num2(r.figures.winRate * 100),
                num2(r.figures.maxDrawdown),
                r.figures.trades,
            ]),
        ];
        sheets.push({ name: 'Sweep Runs', rows: sweepRows });
    }

    return sheets;
}

const pctOf = (v: number, capital: number): number | null => (capital > 0 ? num2((v / capital) * 100) : null);

function comparisonSheets(c: ComparisonExportPayload): SheetData[] {
    const rows: CellValue[][] = [
        ['Strategy', 'Symbol', 'Timeframe', 'Net P&L (USD)', 'Net P&L (%)', 'Profit Factor', 'Win Rate (%)', 'Max Drawdown (%)', 'Trades', 'In-sample Net (USD)', 'Out-of-sample Net (USD)', 'Check'],
        ...c.rows.map((r): CellValue[] => [
            r.strategy,
            r.symbol,
            r.timeframe,
            num2(r.figures.net),
            pctOf(r.figures.net, r.capital),
            r.figures.profitFactor === null ? null : Number(r.figures.profitFactor.toFixed(3)),
            r.figures.winRate === null ? null : num2(r.figures.winRate * 100),
            pctOf(r.figures.maxDrawdown, r.capital),
            r.figures.trades,
            r.figures.split ? num2(r.figures.split.is.net) : null,
            r.figures.split ? num2(r.figures.split.oos.net) : null,
            r.check ?? '',
        ]),
    ];
    // The number keeps names unique once Excel's 31-character limit cuts them.
    const perStrategy = c.reports.flatMap((p, i) =>
        buildSheets({ ...p, sweepRuns: [] }).map((sheet) => ({ ...sheet, name: `${i + 1} ${sheet.name} · ${p.strategyName}` })),
    );
    return [{ name: 'Comparison', rows }, ...perStrategy];
}

const comparisonTitle = (c: ComparisonExportPayload): string => `Comparison of ${c.reports.map((p) => p.strategyName).join(', ')}`;

// ── 1. Standard Excel XML Spreadsheet 2003 (SpreadsheetML) ──────────────────────────────────────

export function exportBacktestXml(payload: BacktestExportPayload): string {
    return sheetsXml(`${payload.strategyName} — ${payload.symbol} ${payload.timeframe}`, buildSheets(payload));
}

export function exportComparisonXml(c: ComparisonExportPayload): string {
    return sheetsXml(comparisonTitle(c), comparisonSheets(c));
}

function sheetsXml(title: string, sheets: SheetData[]): string {
    const renderSheet = (sheet: SheetData): string => {
        const rowsXml = sheet.rows
            .map((row, rIdx) => {
                const cells = row
                    .map((cell) => {
                        const style = rIdx === 0 ? ' ss:StyleID="hdr"' : '';
                        if (cell === null || cell === undefined || cell === '') {
                            return `<Cell${style}><Data ss:Type="String"></Data></Cell>`;
                        }
                        if (typeof cell === 'number' && Number.isFinite(cell)) {
                            return `<Cell${style}><Data ss:Type="Number">${cell}</Data></Cell>`;
                        }
                        return `<Cell${style}><Data ss:Type="String">${escXml(String(cell))}</Data></Cell>`;
                    })
                    .join('');
                return `<Row>${cells}</Row>`;
            })
            .join('\n');
        return `<Worksheet ss:Name="${escXml(safeSheetName(sheet.name))}"><Table>\n${rowsXml}\n</Table></Worksheet>`;
    };

    return [
        '<?xml version="1.0" encoding="UTF-8"?>',
        '<?mso-application progid="Excel.Sheet"?>',
        '<Workbook xmlns="urn:schemas-microsoft-com:office:spreadsheet"',
        ' xmlns:o="urn:schemas-microsoft-com:office:office"',
        ' xmlns:x="urn:schemas-microsoft-com:office:excel"',
        ' xmlns:ss="urn:schemas-microsoft-com:office:spreadsheet">',
        '<DocumentProperties xmlns="urn:schemas-microsoft-com:office:office">',
        `<Title>${escXml(title)}</Title>`,
        `<Created>${new Date().toISOString()}</Created>`,
        '</DocumentProperties>',
        '<Styles>',
        '<Style ss:ID="Default" ss:Name="Normal"><Font ss:FontName="Calibri" ss:Size="11"/></Style>',
        '<Style ss:ID="hdr"><Font ss:FontName="Calibri" ss:Size="11" ss:Bold="1"/><Interior ss:Color="#E6ECF5" ss:Pattern="Solid"/></Style>',
        '</Styles>',
        ...sheets.map(renderSheet),
        '</Workbook>',
    ].join('\n');
}

// ── 2. Native Multi-Sheet XLSX (Office Open XML ZIP, zero dependencies) ─────────────────────────

const CRC_TABLE = (() => {
    const t = new Uint32Array(256);
    for (let i = 0; i < 256; i += 1) {
        let c = i;
        for (let k = 0; k < 8; k += 1) c = (c & 1) !== 0 ? 0xedb88320 ^ (c >>> 1) : c >>> 1;
        t[i] = c >>> 0;
    }
    return t;
})();

function crc32(bytes: Uint8Array): number {
    let crc = 0xffffffff;
    for (let i = 0; i < bytes.length; i += 1) crc = CRC_TABLE[(crc ^ bytes[i]!) & 0xff]! ^ (crc >>> 8);
    return (crc ^ 0xffffffff) >>> 0;
}

function buildZip(entries: Array<{ path: string; data: Uint8Array }>): Uint8Array {
    const enc = new TextEncoder();
    const localParts: Uint8Array[] = [];
    const centralParts: Uint8Array[] = [];
    let offset = 0;

    for (const entry of entries) {
        const nameBytes = enc.encode(entry.path);
        const crc = crc32(entry.data);
        const size = entry.data.length;

        const local = new Uint8Array(30 + nameBytes.length);
        const lv = new DataView(local.buffer);
        lv.setUint32(0, 0x04034b50, true);
        lv.setUint16(4, 20, true);
        lv.setUint16(6, 0, true);
        lv.setUint16(8, 0, true); // stored (uncompressed)
        lv.setUint16(10, 0, true);
        lv.setUint16(12, 0, true);
        lv.setUint32(14, crc, true);
        lv.setUint32(18, size, true);
        lv.setUint32(22, size, true);
        lv.setUint16(26, nameBytes.length, true);
        lv.setUint16(28, 0, true);
        local.set(nameBytes, 30);

        localParts.push(local, entry.data);

        const central = new Uint8Array(46 + nameBytes.length);
        const cv = new DataView(central.buffer);
        cv.setUint32(0, 0x02014b50, true);
        cv.setUint16(4, 20, true);
        cv.setUint16(6, 20, true);
        cv.setUint16(8, 0, true);
        cv.setUint16(10, 0, true);
        cv.setUint16(12, 0, true);
        cv.setUint16(14, 0, true);
        cv.setUint32(16, crc, true);
        cv.setUint32(20, size, true);
        cv.setUint32(24, size, true);
        cv.setUint16(28, nameBytes.length, true);
        cv.setUint16(30, 0, true);
        cv.setUint16(32, 0, true);
        cv.setUint16(34, 0, true);
        cv.setUint16(36, 0, true);
        cv.setUint32(38, 0, true);
        cv.setUint32(42, offset, true);
        central.set(nameBytes, 46);
        centralParts.push(central);

        offset += local.length + size;
    }

    const centralSize = centralParts.reduce((s, a) => s + a.length, 0);
    const eocd = new Uint8Array(22);
    const ev = new DataView(eocd.buffer);
    ev.setUint32(0, 0x06054b50, true);
    ev.setUint16(4, 0, true);
    ev.setUint16(6, 0, true);
    ev.setUint16(8, entries.length, true);
    ev.setUint16(10, entries.length, true);
    ev.setUint32(12, centralSize, true);
    ev.setUint32(16, offset, true);
    ev.setUint16(20, 0, true);

    const totalLen = offset + centralSize + eocd.length;
    const out = new Uint8Array(totalLen);
    let pos = 0;
    for (const part of localParts) {
        out.set(part, pos);
        pos += part.length;
    }
    for (const part of centralParts) {
        out.set(part, pos);
        pos += part.length;
    }
    out.set(eocd, pos);
    return out;
}

function colRef(index: number): string {
    let n = index + 1;
    let s = '';
    while (n > 0) {
        const rem = (n - 1) % 26;
        s = String.fromCharCode(65 + rem) + s;
        n = Math.floor((n - 1) / 26);
    }
    return s;
}

function buildWorksheetXml(sheet: SheetData): string {
    const rowsXml = sheet.rows
        .map((row, rIdx) => {
            const rowNum = rIdx + 1;
            const styleAttr = rIdx === 0 ? ' s="1"' : '';
            const cells = row
                .map((cell, cIdx) => {
                    const ref = `${colRef(cIdx)}${rowNum}`;
                    if (cell === null || cell === undefined || cell === '') return '';
                    if (typeof cell === 'number' && Number.isFinite(cell)) {
                        return `<c r="${ref}"${styleAttr}><v>${cell}</v></c>`;
                    }
                    return `<c r="${ref}" t="inlineStr"${styleAttr}><is><t>${escXml(String(cell))}</t></is></c>`;
                })
                .join('');
            return `<row r="${rowNum}">${cells}</row>`;
        })
        .join('');
    return `<?xml version="1.0" encoding="UTF-8" standalone="yes"?><worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData>${rowsXml}</sheetData></worksheet>`;
}

export function exportBacktestXlsx(payload: BacktestExportPayload): Uint8Array {
    return sheetsXlsx(buildSheets(payload));
}

export function exportComparisonXlsx(c: ComparisonExportPayload): Uint8Array {
    return sheetsXlsx(comparisonSheets(c));
}

function sheetsXlsx(sheets: SheetData[]): Uint8Array {
    const enc = new TextEncoder();

    const contentTypes = [
        '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>',
        '<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">',
        '<Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>',
        '<Default Extension="xml" ContentType="application/xml"/>',
        '<Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/>',
        '<Override PartName="/xl/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml"/>',
        ...sheets.map((_, i) => `<Override PartName="/xl/worksheets/sheet${i + 1}.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/>`),
        '</Types>',
    ].join('');

    const rootRels =
        '<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/></Relationships>';

    const wbXml = [
        '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>',
        '<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">',
        '<sheets>',
        ...sheets.map((s, i) => `<sheet name="${escXml(safeSheetName(s.name))}" sheetId="${i + 1}" r:id="rId${i + 1}"/>`),
        '</sheets></workbook>',
    ].join('');

    const wbRels = [
        '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>',
        '<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">',
        ...sheets.map((_, i) => `<Relationship Id="rId${i + 1}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet${i + 1}.xml"/>`),
        `<Relationship Id="rId${sheets.length + 1}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/>`,
        '</Relationships>',
    ].join('');

    const stylesXml =
        '<?xml version="1.0" encoding="UTF-8" standalone="yes"?><styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><fonts count="2"><font><sz val="11"/><name val="Calibri"/></font><font><b/><sz val="11"/><name val="Calibri"/></font></fonts><fills count="3"><fill><patternFill patternType="none"/></fill><fill><patternFill patternType="gray125"/></fill><fill><patternFill patternType="solid"><fgColor rgb="FFE6ECF5"/></patternFill></fill></fills><borders count="1"><border/></borders><cellStyleXfs count="1"><xf numFmtId="0" fontId="0" fillId="0" borderId="0"/></cellStyleXfs><cellXfs count="2"><xf numFmtId="0" fontId="0" fillId="0" borderId="0" xfId="0"/><xf numFmtId="0" fontId="1" fillId="2" borderId="0" xfId="0" applyFont="1" applyFill="1"/></cellXfs></styleSheet>';

    const entries: Array<{ path: string; data: Uint8Array }> = [
        { path: '[Content_Types].xml', data: enc.encode(contentTypes) },
        { path: '_rels/.rels', data: enc.encode(rootRels) },
        { path: 'xl/workbook.xml', data: enc.encode(wbXml) },
        { path: 'xl/_rels/workbook.xml.rels', data: enc.encode(wbRels) },
        { path: 'xl/styles.xml', data: enc.encode(stylesXml) },
        ...sheets.map((s, i) => ({ path: `xl/worksheets/sheet${i + 1}.xml`, data: enc.encode(buildWorksheetXml(s)) })),
    ];

    return buildZip(entries);
}

// ── 3. Standalone Visual HTML Report (.html) ────────────────────────────────────────────────────

function equitySvg(points: ReadonlyArray<{ x: number; y: number }>): string {
    if (points.length < 2) return '<div class="empty">No equity curve data.</div>';
    const w = 900;
    const h = 210;
    const padL = 12;
    const padR = 54;
    const padT = 14;
    const padB = 22;
    const cw = w - padL - padR;
    const ch = h - padT - padB;
    let minV = 0;
    let maxV = 0;
    for (const p of points) {
        if (p.y < minV) minV = p.y;
        if (p.y > maxV) maxV = p.y;
    }
    const span = Math.max(10, maxV - minV);
    minV -= span * 0.08;
    maxV += span * 0.08;
    const xOf = (i: number) => padL + (i / (points.length - 1)) * cw;
    const yOf = (v: number) => padT + ch - ((v - minV) / (maxV - minV)) * ch;
    const y0 = yOf(0);
    const coords = points.map((p, i) => `${xOf(i).toFixed(1)},${yOf(p.y).toFixed(1)}`).join(' ');
    const area = `${padL},${y0.toFixed(1)} ${coords} ${(padL + cw).toFixed(1)},${y0.toFixed(1)}`;
    const ticks = [0, 0.25, 0.5, 0.75, 1].map((t) => {
        const v = minV + (maxV - minV) * t;
        const y = yOf(v).toFixed(1);
        return `<line x1="${padL}" y1="${y}" x2="${padL + cw}" y2="${y}" stroke="#2a2b30" stroke-width="1"/><text x="${padL + cw + 6}" y="${(Number(y) + 3).toFixed(1)}" fill="#868a96" font-size="11">${Math.round(v)}</text>`;
    });
    return `<svg viewBox="0 0 ${w} ${h}" width="100%" height="${h}" xmlns="http://www.w3.org/2000/svg">
<defs>
  <clipPath id="clipPos"><rect x="${padL}" y="${padT}" width="${cw}" height="${Math.max(0, y0 - padT)}"/></clipPath>
  <clipPath id="clipNeg"><rect x="${padL}" y="${y0}" width="${cw}" height="${Math.max(0, padT + ch - y0)}"/></clipPath>
</defs>
${ticks.join('')}
<polygon points="${area}" fill="#089981" fill-opacity="0.22" clip-path="url(#clipPos)"/>
<polyline points="${coords}" fill="none" stroke="#089981" stroke-width="1.8" clip-path="url(#clipPos)"/>
<polygon points="${area}" fill="#f23645" fill-opacity="0.25" clip-path="url(#clipNeg)"/>
<polyline points="${coords}" fill="none" stroke="#f23645" stroke-width="1.8" clip-path="url(#clipNeg)"/>
</svg>`;
}

function reportSections(payload: BacktestExportPayload): string {
    const { report } = payload;
    const a = report.analytics;
    const pAll = a.performance.all;
    const pLong = a.performance.long;
    const pShort = a.performance.short;
    const tAll = a.tradesAnalysis.all;
    const tLong = a.tradesAnalysis.long;
    const tShort = a.tradesAnalysis.short;
    const dAll = a.duration.all;
    const dLong = a.duration.long;
    const dShort = a.duration.short;

    const metricRow = (name: string, all: string, long: string, short: string) =>
        `<tr><td class="m">${escHtml(name)}</td><td>${escHtml(all)}</td><td>${escHtml(long)}</td><td>${escHtml(short)}</td></tr>`;

    const tradesHtml = a.tradeDetails
        .map(
            (t) =>
                `<tr><td>${t.num} <span class="pill ${t.side}">${t.side}</span></td><td>${escHtml(isoDateTime(t.openedAt))}<br><b>${t.entry}</b></td><td>${escHtml(isoDateTime(t.closedAt))} ${escHtml(t.reason.toUpperCase())}<br><b>${t.exit}</b></td><td>${t.volume}</td><td class="${t.net >= 0 ? 'pos' : 'neg'}">${escHtml(fmtUsd(t.net, true))}</td><td>${escHtml(fmtUsd(t.mfe))}</td><td>${escHtml(fmtUsd(t.mae))}</td><td>${escHtml(fmtUsd(t.cumNet, true))}</td></tr>`,
        )
        .join('');

    const sweepSection =
        payload.sweepRuns && payload.sweepRuns.length > 1
            ? `<section class="card"><h2>Sweep Runs (${payload.sweepRuns.length})</h2><table><thead><tr><th>#</th><th>Symbol</th><th>TF</th>${(payload.sweptKeys ?? []).map((k) => `<th>${escHtml(k)}</th>`).join('')}<th>Net P&amp;L</th><th>PF</th><th>Win Rate</th><th>Max DD</th><th>Trades</th></tr></thead><tbody>${payload.sweepRuns
                  .map(
                      (r, i) =>
                          `<tr><td>${i + 1}</td><td>${escHtml(r.symbol)}</td><td>${escHtml(r.timeframe)}</td>${(payload.sweptKeys ?? []).map((k) => `<td>${escHtml(String(r.inputs[k] ?? ''))}</td>`).join('')}<td class="${r.figures.net >= 0 ? 'pos' : 'neg'}">${escHtml(fmtUsd(r.figures.net, true))}</td><td>${escHtml(fmtNum(r.figures.profitFactor))}</td><td>${escHtml(fmtPct(r.figures.winRate))}</td><td>${escHtml(fmtUsd(-r.figures.maxDrawdown))}</td><td>${r.figures.trades}</td></tr>`,
                  )
                  .join('')}</tbody></table></section>`
            : '';

    return `  <section class="card">
    <h1>${escHtml(payload.strategyName)}</h1>
    <div class="sub">${escHtml(payload.symbol)} · ${escHtml(payload.timeframe)} · ${escHtml(isoDate(payload.from))} to ${escHtml(isoDate(payload.to))} · Initial Capital ${escHtml(fmtUsd(payload.props.capital))}</div>
    <div class="kpis">
      <div class="kpi"><label>Net Profit</label><strong class="${pAll.netProfit >= 0 ? 'pos' : 'neg'}">${escHtml(fmtUsd(pAll.netProfit, true))}</strong></div>
      <div class="kpi"><label>Trades</label><strong>${tAll.closed}</strong></div>
      <div class="kpi"><label>Win Rate</label><strong>${escHtml(fmtPct(tAll.winRate))} (${tAll.wins} | ${tAll.losses})</strong></div>
      <div class="kpi"><label>Max Drawdown</label><strong>${escHtml(fmtUsd(pAll.maxDrawdown))} (${escHtml(fmtPct(pAll.maxDrawdownPct))})</strong></div>
      <div class="kpi"><label>Profit Factor</label><strong class="${(pAll.profitFactor ?? 0) >= 1 ? 'pos' : 'neg'}">${escHtml(fmtNum(pAll.profitFactor, 3))}</strong></div>
    </div>
  </section>
  <section class="card">
    <h2>Equity Curve (Net P&amp;L)</h2>
    ${equitySvg(report.equity)}
  </section>
  <section class="card">
    <h2>Performance &amp; Trades Analysis</h2>
    <table>
      <thead><tr><th>Metric</th><th>All</th><th>Long</th><th>Short</th></tr></thead>
      <tbody>
        ${metricRow('Net Profit', fmtUsd(pAll.netProfit, true), fmtUsd(pLong.netProfit, true), fmtUsd(pShort.netProfit, true))}
        ${metricRow('CAGR', fmtPct(pAll.cagr), fmtPct(pLong.cagr), fmtPct(pShort.cagr))}
        ${metricRow('Gross Profit', fmtUsd(pAll.grossProfit), fmtUsd(pLong.grossProfit), fmtUsd(pShort.grossProfit))}
        ${metricRow('Gross Loss', fmtUsd(pAll.grossLoss), fmtUsd(pLong.grossLoss), fmtUsd(pShort.grossLoss))}
        ${metricRow('Profit Factor', fmtNum(pAll.profitFactor, 3), fmtNum(pLong.profitFactor, 3), fmtNum(pShort.profitFactor, 3))}
        ${metricRow('Average P&L per Day', fmtUsd(pAll.avgPnlPerDay), fmtUsd(pLong.avgPnlPerDay), fmtUsd(pShort.avgPnlPerDay))}
        ${metricRow('Average P&L per Week', fmtUsd(pAll.avgPnlPerWeek), fmtUsd(pLong.avgPnlPerWeek), fmtUsd(pShort.avgPnlPerWeek))}
        ${metricRow('Calmar / Sharpe / Sortino', `${fmtNum(pAll.calmar, 3)} / ${fmtNum(pAll.sharpe, 3)} / ${fmtNum(pAll.sortino, 3)}`, '—', '—')}
        ${metricRow('Closed / Wins / Losses', `${tAll.closed} / ${tAll.wins} / ${tAll.losses}`, `${tLong.closed} / ${tLong.wins} / ${tLong.losses}`, `${tShort.closed} / ${tShort.wins} / ${tShort.losses}`)}
        ${metricRow('Win Rate', fmtPct(tAll.winRate), fmtPct(tLong.winRate), fmtPct(tShort.winRate))}
        ${metricRow('Avg Winning Trade', tAll.avgWin === null ? '—' : fmtUsd(tAll.avgWin), tLong.avgWin === null ? '—' : fmtUsd(tLong.avgWin), tShort.avgWin === null ? '—' : fmtUsd(tShort.avgWin))}
        ${metricRow('Avg Losing Trade', tAll.avgLoss === null ? '—' : fmtUsd(tAll.avgLoss), tLong.avgLoss === null ? '—' : fmtUsd(tLong.avgLoss), tShort.avgLoss === null ? '—' : fmtUsd(tShort.avgLoss))}
        ${metricRow('Avg Trade Duration (bars)', fmtNum(dAll.avgDurationBars), fmtNum(dLong.avgDurationBars), fmtNum(dShort.avgDurationBars))}
        ${metricRow('Longest / Shortest Trade (bars)', `${dAll.longestTradeBars} / ${dAll.shortestTradeBars}`, `${dLong.longestTradeBars} / ${dLong.shortestTradeBars}`, `${dShort.longestTradeBars} / ${dShort.shortestTradeBars}`)}
      </tbody>
    </table>
  </section>
  ${sweepSection}
  <section class="card">
    <h2>Trades Log (${a.tradeDetails.length})</h2>
    <table>
      <thead><tr><th>Trade #</th><th>Entry</th><th>Exit</th><th>Size</th><th>Net P&amp;L</th><th>MFE</th><th>MAE</th><th>Cumulative P&amp;L</th></tr></thead>
      <tbody>${tradesHtml || '<tr><td colspan="8" style="text-align:center;color:#868a96">No closed trades.</td></tr>'}</tbody>
    </table>
  </section>`;
}

export function exportBacktestHtml(payload: BacktestExportPayload): string {
    return htmlDocument(`${payload.strategyName} — ${payload.symbol} ${payload.timeframe} Backtest Report`, reportSections(payload));
}

export function exportComparisonHtml(c: ComparisonExportPayload): string {
    const pctCell = (v: number, capital: number): string => {
        const pct = pctOf(v, capital);
        return pct === null ? '—' : `${pct.toFixed(2)}%`;
    };
    const rows = c.rows
        .map(
            (r) =>
                `<tr><td>${escHtml(r.strategy)}</td><td>${escHtml(`${r.symbol} ${r.timeframe}`)}</td><td class="${r.figures.net >= 0 ? 'pos' : 'neg'}">${escHtml(fmtUsd(r.figures.net, true))}</td><td>${escHtml(pctCell(r.figures.net, r.capital))}</td><td>${escHtml(fmtNum(r.figures.profitFactor))}</td><td>${escHtml(fmtPct(r.figures.winRate))}</td><td>${escHtml(pctCell(r.figures.maxDrawdown, r.capital))}</td><td>${r.figures.trades}</td><td>${r.figures.split ? `${escHtml(fmtUsd(r.figures.split.is.net, true))} → ${escHtml(fmtUsd(r.figures.split.oos.net, true))}` : '—'}</td><td>${escHtml(r.check ?? '—')}</td></tr>`,
        )
        .join('');
    const table = `<section class="card">
    <h1>${escHtml(comparisonTitle(c))}</h1>
    <div class="sub">${escHtml(isoDate(c.from))} to ${escHtml(isoDate(c.to))} · best run of each strategy on each market</div>
    <table>
      <thead><tr><th>Strategy</th><th>Market</th><th>Net P&amp;L</th><th>Net %</th><th>PF</th><th>Win Rate</th><th>Max DD %</th><th>Trades</th><th>In sample → Out of sample</th><th>Check</th></tr></thead>
      <tbody>${rows}</tbody>
    </table>
  </section>`;
    return htmlDocument(comparisonTitle(c), [table, ...c.reports.map(reportSections)].join('\n'));
}

function htmlDocument(title: string, body: string): string {
    return `<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="UTF-8"/>
<title>${escHtml(title)}</title>
<style>
  :root { color-scheme: dark; }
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
  @media print { body { background:#fff; color:#111; } .card, .kpi { background:#fff; border-color:#ddd; } h1, h2, td, .kpi strong { color:#111; } }
</style>
</head>
<body>
<div class="wrap">
${body}
</div>
</body>
</html>`;
}

export function comparisonFilename(c: ComparisonExportPayload, ext: 'html' | 'xlsx' | 'xml'): string {
    return `backtest-comparison-${c.reports.length}-strategies-${isoDate(c.from)}_${isoDate(c.to)}.${ext}`;
}

export function exportFilename(payload: BacktestExportPayload, ext: 'html' | 'xlsx' | 'xml'): string {
    const slug = `${payload.strategyName || 'backtest'}-${payload.symbol}-${payload.timeframe}`
        .toLowerCase()
        .replace(/[^a-z0-9]+/g, '-')
        .replace(/^-|-$/g, '')
        .slice(0, 60);
    return `${slug || 'backtest-report'}-${isoDate(payload.from)}_${isoDate(payload.to)}.${ext}`;
}

export function downloadExport(filename: string, content: string | Uint8Array, mime: string): void {
    const data: BlobPart = typeof content === 'string' ? content : new Uint8Array(content);
    const blob = new Blob([data], { type: mime });
    const url = URL.createObjectURL(blob);
    const a = document.createElement('a');
    a.href = url;
    a.download = filename;
    document.body.append(a);
    a.click();
    a.remove();
    setTimeout(() => URL.revokeObjectURL(url), 1000);
}
