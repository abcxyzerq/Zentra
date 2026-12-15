import { describe, expect, it } from 'vitest';
import { runBacktest } from '../desktop/algo/backtest';
import {
    comparisonFilename,
    exportBacktestHtml,
    exportBacktestXlsx,
    exportBacktestXml,
    exportComparisonHtml,
    exportComparisonXlsx,
    exportComparisonXml,
    type BacktestExportPayload,
    type ComparisonExportPayload,
} from '../desktop/algo/backtest-export';
import { backtestReport } from '../desktop/algo/backtest-report';
import { createBacktestWorkerHandler, type BacktestWorkerReply } from '../desktop/algo/backtest-runner';
import { createLiveSimulation, LIVE_CURVE_STEPS, resampleNetCurve } from '../desktop/algo/live-simulation';
import { runMonteCarlo } from '../desktop/algo/monte-carlo';
import { DEFAULT_PROPS } from '../desktop/algo/properties';
import {
    bestPerSymbol,
    buildSymbolTimeframeMatrix,
    countActiveFilters,
    defaultSweepFilter,
    filterAndRankSweepRuns,
} from '../desktop/algo/sweep-filter';
import type { ScriptTarget } from '../desktop/indicators/script/runtime';
import { PaperAccount, type PaperSpec } from '../desktop/replay/paper';
import type { OHLCV } from '../src/plugin';

const DAY = 86_400_000;
const H = 3_600_000;
const T0 = Date.UTC(2026, 10, 1, 0, 0);

const SPEC: PaperSpec = {
    symbol: 'BTCUSD',
    digits: 2,
    tickSize: 1,
    tickValueProfit: 1,
    tickValueLoss: 1,
    volumeMin: 0.01,
    volumeMax: 100,
    volumeStep: 0.01,
    currencyProfit: 'USD',
    spread: 0,
};

const bar = (i: number, open: number, high: number, low: number, close: number, step = H): OHLCV => ({
    time: T0 + i * step,
    open,
    high,
    low,
    close,
    volume: 10,
});

describe('PaperAccount & backtest MFE / MAE / duration bars', () => {
    it('tracks MFE, MAE and holding bars for closed long and short trades', () => {
        const acct = new PaperAccount({ balance: 10_000, prop: false });
        acct.setSpec(SPEC);
        acct.bar('BTCUSD', bar(0, 100, 100, 100, 100));
        acct.place({ symbol: 'BTCUSD', type: 'buy', volume: 2, sl: 85, tp: 130 });
        // Bar 1 dips to 92 (-16 USD) and rises to 112 (+24 USD)
        acct.bar('BTCUSD', bar(1, 100, 112, 92, 105));
        // Bar 2 rises to 120 (+40 USD) then closes at 110 (+20 USD)
        acct.bar('BTCUSD', bar(2, 105, 120, 104, 110));
        acct.closePosition(acct.positions[0]!.ticket);

        expect(acct.history).toHaveLength(1);
        const closed = acct.history[0]!;
        expect(closed.profit).toBe(20);
        expect(closed.mfe).toBe(40);
        expect(closed.mae).toBe(-16);
        expect(closed.bars).toBe(2);
    });

    it('propagates MFE, MAE and bars through runBacktest into backtestReport analytics', () => {
        const bars: OHLCV[] = [
            bar(0, 100, 102, 98, 100, DAY),
            bar(1, 100, 115, 95, 110, DAY), // long opens at 100, dips to 95 (MAE -5), rallies to 115 (MFE +15)
            bar(2, 110, 118, 108, 112, DAY), // still long, MFE +18
            bar(3, 112, 114, 105, 106, DAY), // reverses to short at open 112 (long closes +12), short dips to 105 (+7)
            bar(4, 106, 116, 104, 115, DAY), // short runs against to 116 (-4), closes flat on bar 5 open
            bar(5, 115, 115, 115, 115, DAY),
        ];
        const target: ScriptTarget = {
            signal: [1, null, -1, null, 0, null],
            volume: [1, 1, 1, 1, 1, 1],
            sl: [0, 0, 0, 0, 0, 0],
            tp: [0, 0, 0, 0, 0, 0],
        };
        const bt = runBacktest(bars, target, { spec: SPEC, props: { ...DEFAULT_PROPS, capital: 10_000 } });
        const report = backtestReport(bt, 10_000, 'BTCUSD');
        const a = report.analytics;

        expect(a.tradeDetails).toHaveLength(2);
        const [t1, t2] = a.tradeDetails;
        expect(t1!.side).toBe('long');
        expect(t1!.net).toBe(12);
        expect(t1!.mfe).toBe(18);
        expect(t1!.mae).toBe(-5);
        expect(t1!.bars).toBeGreaterThanOrEqual(2);
        expect(t2!.side).toBe('short');
        expect(t2!.net).toBe(-3);
        expect(t2!.cumNet).toBe(9);

        expect(a.performance.all.netProfit).toBe(9);
        expect(a.performance.long.netProfit).toBe(12);
        expect(a.performance.short.netProfit).toBe(-3);
        expect(a.tradesAnalysis.all.closed).toBe(2);
        expect(a.tradesAnalysis.all.wins).toBe(1);
        expect(a.tradesAnalysis.all.losses).toBe(1);
        expect(a.dailyPnl.length).toBeGreaterThanOrEqual(1);
        expect(a.weekdayPnl).toHaveLength(7);
        expect(a.pnlBins.length).toBeGreaterThanOrEqual(2);
    });
});

describe('Monte Carlo simulation engine', () => {
    const sampleTrades = Array.from({ length: 30 }, (_, i) => {
        const win = i % 5 !== 0 && i % 7 !== 0;
        const net = win ? 240 : -180;
        return {
            key: `t#${i + 1}`,
            num: i + 1,
            side: (i % 2 === 0 ? 'long' : 'short') as 'long' | 'short',
            openedAt: T0 + i * DAY,
            closedAt: T0 + i * DAY + H * 4,
            entry: 100,
            exit: win ? 102 : 98,
            volume: 1,
            net,
            mfe: win ? 280 : 40,
            mae: win ? -60 : -210,
            bars: 4,
            cumNet: 0,
            reason: win ? 'tp' : 'sl',
            commission: 0,
        };
    });

    it('produces ordered percentile bands, stratified Best..Worst paths, and MAE-aware drawdowns', () => {
        const sim = runMonteCarlo(sampleTrades, { capital: 10_000, method: 'resample', runs: 300, ddMultiplier: 2, samplePaths: 20 });
        expect(sim.tradeCount).toBe(30);
        expect(sim.sampledPaths).toHaveLength(20);
        expect(sim.sampledPaths[0]!.tag).toBe('Worst');
        expect(sim.sampledPaths[19]!.tag).toBe('Best');
        expect(sim.sampledPaths[19]!.finalNet).toBeGreaterThanOrEqual(sim.sampledPaths[0]!.finalNet);

        for (let i = 0; i < sim.tradeCount; i += 1) {
            expect(sim.percentiles.p5[i]!).toBeLessThanOrEqual(sim.percentiles.p25[i]!);
            expect(sim.percentiles.p25[i]!).toBeLessThanOrEqual(sim.percentiles.p50[i]!);
            expect(sim.percentiles.p50[i]!).toBeLessThanOrEqual(sim.percentiles.p75[i]!);
            expect(sim.percentiles.p75[i]!).toBeLessThanOrEqual(sim.percentiles.p95[i]!);
        }
        expect(sim.actualOpenMaxDd).toBeGreaterThan(0);
        expect(sim.outcomeDist.bins[sim.outcomeDist.bins.length - 1]!.cumulativePct).toBeCloseTo(100, 4);
        expect(sim.drawdownDist.bins[sim.drawdownDist.bins.length - 1]!.cumulativePct).toBeCloseTo(100, 4);
    });

    it('keeps final net P&L identical across shuffled runs while varying max drawdown', () => {
        const sim = runMonteCarlo(sampleTrades, { capital: 10_000, method: 'shuffle', runs: 150, samplePaths: 15 });
        const expectedFinal = sampleTrades.reduce((s, t) => s + t.net, 0);
        expect(sim.probOfProfit).toBe(100);
        expect(sim.medianOutcome).toBeCloseTo(expectedFinal, 6);
        expect(sim.sampledPaths[0]!.finalNet).toBeCloseTo(expectedFinal, 6);
    });

    it('handles empty trade lists safely without NaN', () => {
        const sim = runMonteCarlo([], { capital: 10_000, method: 'resample' });
        expect(sim.tradeCount).toBe(0);
        expect(sim.sampledPaths).toEqual([]);
        expect(sim.probOfProfit).toBe(0);
    });
});

describe('Multi-symbol & multi-timeframe sweep filters', () => {
    const runs = [
        { symbol: 'BTCUSD', timeframe: '5', figures: { net: 3500, profitFactor: 1.8, winRate: 0.55, maxDrawdown: 900, trades: 74 } },
        { symbol: 'BTCUSD', timeframe: '15', figures: { net: 1200, profitFactor: 1.3, winRate: 0.48, maxDrawdown: 600, trades: 12 } },
        { symbol: 'ETHUSD', timeframe: '5', figures: { net: -400, profitFactor: 0.85, winRate: 0.35, maxDrawdown: 1800, trades: 65 } },
        { symbol: 'ETHUSD', timeframe: '15', figures: { net: 2100, profitFactor: 2.1, winRate: 0.62, maxDrawdown: 500, trades: 40 } },
        { symbol: 'XAUUSD', timeframe: '60', figures: { net: 4200, profitFactor: 2.6, winRate: 0.7, maxDrawdown: 450, trades: 8 } },
    ];

    it('filters by symbol, timeframe, trade count, profit factor, win rate, max DD and profitable-only', () => {
        const f = defaultSweepFilter('net');
        f.minTrades = 20;
        f.profitableOnly = true;
        expect(countActiveFilters(f)).toBe(2);
        const res = filterAndRankSweepRuns(runs, f);
        expect(res.matched.map((r) => `${r.symbol}:${r.timeframe}`)).toEqual(['BTCUSD:5', 'ETHUSD:15']);

        f.symbols = ['ETHUSD'];
        f.timeframes = ['15'];
        f.minProfitFactor = 2.0;
        f.minWinRatePct = 60;
        f.maxDrawdown = 600;
        expect(countActiveFilters(f)).toBe(7);
        const narrow = filterAndRankSweepRuns(runs, f);
        expect(narrow.visible).toHaveLength(1);
        expect(narrow.visible[0]!.symbol).toBe('ETHUSD');
    });

    it('builds best-per-symbol list and Symbol × Timeframe matrix', () => {
        const { matched } = filterAndRankSweepRuns(runs, defaultSweepFilter('net'));
        const best = bestPerSymbol(matched);
        expect(best.map((r) => `${r.symbol}:${r.timeframe}`)).toEqual(['XAUUSD:60', 'BTCUSD:5', 'ETHUSD:15']);

        const matrix = buildSymbolTimeframeMatrix(matched, ['BTCUSD', 'ETHUSD'], ['5', '15']);
        expect(matrix.get('BTCUSD|5')?.figures.net).toBe(3500);
        expect(matrix.get('ETHUSD|15')?.figures.net).toBe(2100);
    });
});

describe('Backtest report exporters (HTML, XML, XLSX)', () => {
    const bars: OHLCV[] = [bar(0, 100, 101, 99, 100, DAY), bar(1, 100, 110, 98, 108, DAY), bar(2, 108, 112, 107, 110, DAY)];
    const target: ScriptTarget = { signal: [1, 0, null], volume: [1, 1, 1], sl: [0, 0, 0], tp: [0, 0, 0] };
    const bt = runBacktest(bars, target, { spec: SPEC, props: { ...DEFAULT_PROPS, capital: 10_000 } });
    const report = backtestReport(bt, 10_000, 'BTCUSD');

    const payload: BacktestExportPayload = {
        strategyName: 'FVG & Sweep <v1>',
        symbol: 'BTCUSD',
        timeframe: '5m',
        from: bars[0]!.time,
        to: bars[2]!.time,
        report,
        props: { ...DEFAULT_PROPS, capital: 10_000 },
        costs: 0,
        inputs: { rr: 2 },
        sweptKeys: ['rr'],
        sweepRuns: [
            { symbol: 'BTCUSD', timeframe: '5m', inputs: { rr: 2 }, figures: { net: 8, profitFactor: null, winRate: 1, maxDrawdown: 0, trades: 1 } },
            { symbol: 'ETHUSD', timeframe: '15m', inputs: { rr: 2.5 }, figures: { net: 4, profitFactor: 1.5, winRate: 0.5, maxDrawdown: 2, trades: 2 } },
        ],
    };

    it('generates standalone HTML with escaped metadata, inline SVG equity curve, and sweep section', () => {
        const html = exportBacktestHtml(payload);
        expect(html).toContain('<!DOCTYPE html>');
        expect(html).toContain('FVG &amp; Sweep &lt;v1&gt;');
        expect(html).toContain('<svg ');
        expect(html).toContain('Trades Log');
        expect(html).toContain('Sweep Runs (2)');
    });

    it('generates valid Excel SpreadsheetML 2003 XML with all worksheets', () => {
        const xml = exportBacktestXml(payload);
        expect(xml).toContain('<?xml version="1.0" encoding="UTF-8"?>');
        expect(xml).toContain('<?mso-application progid="Excel.Sheet"?>');
        expect(xml).toContain('ss:Name="Summary"');
        expect(xml).toContain('ss:Name="Breakdown"');
        expect(xml).toContain('ss:Name="Trades Log"');
        expect(xml).toContain('ss:Name="Equity Curve"');
        expect(xml).toContain('ss:Name="Sweep Runs"');
        expect(xml).toContain('FVG &amp; Sweep &lt;v1&gt;');
    });

    it('generates a valid multi-sheet OOXML XLSX ZIP archive', () => {
        const xlsx = exportBacktestXlsx(payload);
        expect(xlsx).toBeInstanceOf(Uint8Array);
        expect(xlsx.length).toBeGreaterThan(500);
        // PK\x03\x04 local file header magic
        expect(xlsx[0]).toBe(0x50);
        expect(xlsx[1]).toBe(0x4b);
        expect(xlsx[2]).toBe(0x03);
        expect(xlsx[3]).toBe(0x04);
        const text = new TextDecoder().decode(xlsx);
        expect(text).toContain('[Content_Types].xml');
        expect(text).toContain('xl/workbook.xml');
        expect(text).toContain('xl/worksheets/sheet1.xml');
        expect(text).toContain('xl/worksheets/sheet5.xml');
        expect(text).toContain('Sweep Runs');
    });
    describe('comparison of several strategies', () => {
        const figures = (net: number, oos?: number) => ({
            net,
            profitFactor: 1.5,
            winRate: 0.5,
            maxDrawdown: 200,
            trades: 4,
            ...(oos === undefined ? {} : { split: { is: { net: net - oos, profitFactor: 2, winRate: 0.5, maxDrawdown: 100, trades: 2 }, oos: { net: oos, profitFactor: 1.2, winRate: 0.5, maxDrawdown: 100, trades: 2 } } }),
        });
        const comparison: ComparisonExportPayload = {
            from: payload.from,
            to: payload.to,
            rows: [
                { strategy: 'FVG & Sweep <v1>', symbol: 'BTCUSD', timeframe: '5m', figures: figures(500, 120), capital: 10_000, check: 'Holds up' },
                { strategy: 'Breakout', symbol: 'BTCUSD', timeframe: '5m', figures: figures(-250), capital: 10_000 },
            ],
            reports: [payload, { ...payload, strategyName: 'Breakout' }],
        };

        it('puts every strategy side by side, then the best run of each', () => {
            const xml = exportComparisonXml(comparison);
            const sheets = [...xml.matchAll(/<Worksheet ss:Name="([^"]+)"/g)].map((m) => m[1]);
            expect(sheets[0]).toBe('Comparison');
            expect(sheets).toContain('1 Summary · FVG &amp; Sweep &lt;v1&gt;');
            expect(sheets).toContain('2 Trades Log · Breakout');
            // The per-strategy reports leave the sweep runs to the single-strategy export.
            expect(sheets.some((n) => n?.includes('Sweep Runs'))).toBe(false);
            // Net 500 on 10,000 is 5%; the drawdown of 200 is 2%.
            expect(xml).toMatch(/<Data ss:Type="Number">500<\/Data><\/Cell><Cell><Data ss:Type="Number">5<\/Data><\/Cell>/);
            expect(xml).toContain('<Data ss:Type="Number">120</Data>');
            expect(xml).toContain('Holds up');
        });

        it('keeps sheet names within the 31 characters spreadsheets allow', () => {
            const long = { ...comparison, reports: [{ ...payload, strategyName: 'A strategy with a very long name indeed' }, payload] };
            const names = [...exportComparisonXml(long).matchAll(/<Worksheet ss:Name="([^"]+)"/g)].map((m) => m[1]!.replace(/&[a-z]+;/g, '_'));
            expect(names.every((n) => n.length <= 31)).toBe(true);
            expect(new Set(names).size).toBe(names.length);
        });

        it('writes the comparison as a workbook and an HTML report', () => {
            const text = new TextDecoder().decode(exportComparisonXlsx(comparison));
            expect(text).toContain('Comparison');
            expect(text).toContain('xl/worksheets/sheet9.xml');
            const html = exportComparisonHtml(comparison);
            expect(html.match(/<!DOCTYPE html>/g)).toHaveLength(1);
            expect(html).toContain('Comparison of FVG &amp; Sweep &lt;v1&gt;, Breakout');
            expect(html.match(/<h2>Trades Log/g)).toHaveLength(2);
            expect(comparisonFilename(comparison, 'xlsx')).toMatch(/^backtest-comparison-2-strategies-\d{4}-\d{2}-\d{2}_\d{4}-\d{2}-\d{2}\.xlsx$/);
        });
    });
});

describe('Live 0.5s simulation streaming', () => {
    it('accumulates streamed outcomes and curves into ordered percentiles and Best/Worst paths', () => {
        const live = createLiveSimulation();
        expect(live.count).toBe(0);
        const empty = live.snapshot(10_000, 2);
        expect(empty.runs).toBe(0);
        expect(empty.sampledPaths).toEqual([]);

        live.add({
            outcomes: [
                { net: -400, maxDrawdown: 700, trades: 12, winRate: 0.3 },
                { net: 250, maxDrawdown: 300, trades: 15, winRate: 0.5 },
                { net: 1100, maxDrawdown: 220, trades: 18, winRate: 0.65 },
            ],
            curves: [
                { net: -400, maxDrawdown: 700, winRate: 30, points: resampleNetCurve([10_000, 9_800, 9_600], 10_000, LIVE_CURVE_STEPS), maxLossStreak: 4 },
                { net: 250, maxDrawdown: 300, winRate: 50, points: resampleNetCurve([10_000, 10_100, 10_250], 10_000, LIVE_CURVE_STEPS), maxLossStreak: 2 },
                { net: 1100, maxDrawdown: 220, winRate: 65, points: resampleNetCurve([10_000, 10_500, 11_100], 10_000, LIVE_CURVE_STEPS), maxLossStreak: 1 },
            ],
        });
        expect(live.dirty).toBe(true);
        const snap = live.snapshot(10_000, 2);
        expect(live.dirty).toBe(false);
        expect(snap.runs).toBe(3);
        expect(snap.probOfProfit).toBeCloseTo((2 / 3) * 100, 4);
        expect(snap.medianOutcome).toBe(250);
        expect(snap.sampledPaths).toHaveLength(3);
        expect(snap.sampledPaths[0]!.tag).toBe('Worst');
        expect(snap.sampledPaths[2]!.tag).toBe('Best');
        expect(snap.sampledPaths[2]!.finalNet).toBe(1100);
        expect(snap.actualCurve).toHaveLength(LIVE_CURVE_STEPS);
        expect(snap.outcomeDist.bins.length).toBeGreaterThan(0);
    });

    it('streams live batches on worker progress messages during a multi-run sweep', () => {
        const replies: BacktestWorkerReply[] = [];
        const handler = createBacktestWorkerHandler((m) => replies.push(m));
        const bars: OHLCV[] = Array.from({ length: 12 }, (_, i) => {
            const c = 100 + (i % 4) * 3;
            return bar(i, c, c + 2, c - 2, c, DAY);
        });
        const src = `strategy('LiveSweep', { volume: 1 });
const k = input('k', 1, { min: 1 });
target(close.map((_, i) => (i % (k + 1) === 0 ? 1 : -1)));`;
        handler({
            id: 1,
            type: 'sweep',
            source: src,
            name: 'LiveSweep',
            barsKey: 'k1',
            bars,
            combos: [{ k: 1 }, { k: 2 }, { k: 3 }, { k: 4 }],
            spec: SPEC,
            propValues: {},
            start: bars[0]!.time,
            symbol: 'BTCUSD',
            rankBy: 'net',
            curvePoints: 60,
        });
        const progressWithBatch = replies.filter((r): r is Extract<BacktestWorkerReply, { type: 'progress' }> => r.type === 'progress' && !!r.batch);
        expect(progressWithBatch.length).toBeGreaterThan(0);
        const totalStreamed = progressWithBatch.reduce((s, r) => s + r.batch!.outcomes.length, 0);
        expect(totalStreamed).toBe(4);
        const totalCurves = progressWithBatch.reduce((s, r) => s + (r.batch!.curves?.length ?? 0), 0);
        expect(totalCurves).toBeGreaterThan(0);
    });
});
