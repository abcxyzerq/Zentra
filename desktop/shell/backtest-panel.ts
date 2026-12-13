import { registerIcon, registerSidePanel, type InputValue, type OHLCV, type WidgetContext } from '../../src/plugin';
import type { Vela } from '../../src/Vela';
import { injectStyles } from '../../src/ui';
import { timeframeToMs } from '../../src/data/timeframe';
import { createBarChart } from '@luxalgo/vela-ui/bar-chart';
import { createButton } from '@luxalgo/vela-ui/button';
import { createDataTable, type DataTableColumn } from '@luxalgo/vela-ui/data-table';
import { DatePicker } from '@luxalgo/vela-ui/date-picker';
import { DropdownMenu } from '@luxalgo/vela-ui/dropdown-menu';
import { createLineChart } from '@luxalgo/vela-ui/line-chart';
import { Popover } from '@luxalgo/vela-ui/popover';
import { createTabs } from '@luxalgo/vela-ui/tabs';
import { createToggleGroup } from '@luxalgo/vela-ui/toggle-group';
import { iconEl } from '@luxalgo/vela-ui/icons';
import { el } from '../lib/dom';
import { money } from '../lib/format';
import { readJson, writeJson } from '../lib/storage';
import { runBacktest, type BacktestResult } from '../algo/backtest';
import { backtestReport, type BacktestReport } from '../algo/backtest-report';
import { strategyProps, type StrategyProps } from '../algo/properties';
import { createScriptRunner, fallbackSpec, type SpecLookup } from '../indicators/script/engine';
import type { JournalTrade } from '../journal/model';
import { STYLE as JOURNAL_STYLE, card, duration, label, pct, price, ratio, sideLabel, signed, tone, toneClass, when } from '../journal/ui';
import { BACKTEST_PANEL_ID } from './script-panel';
import { runOnChart, scriptOnChart } from './script-library';
import { isStrategy, scriptIndicatorId, scriptStore } from './script-store';

const SETTINGS_KEY = 'zentra.backtest';
/** Bars loaded before the range so the script's averages and levels are settled when trading starts. */
const WARM_UP_BARS = 300;
/** More points than this in the curve are thinned: the chart has fewer pixels than that. */
const CURVE_POINTS = 1500;
/** A change waits this long for the next one, so typing a property runs the test once. */
const RERUN_DELAY_MS = 300;
/** Loaded bars are used again for this long when only the strategy or its properties change. */
const BARS_FRESH_MS = 5 * 60_000;
const DAY = 86_400_000;

const PRESETS = [
    { value: '1M', label: '1M', months: 1 },
    { value: '3M', label: '3M', months: 3 },
    { value: '6M', label: '6M', months: 6 },
    { value: '1Y', label: '1Y', months: 12 },
    { value: 'custom', label: 'Custom', months: 0 },
] as const;

type Tab = 'overview' | 'trades' | 'report';

interface Settings {
    strategy?: string;
    preset: string;
    /** The custom range, `YYYY-MM-DD`. */
    from?: string;
    to?: string;
    tab: Tab;
}

function loadSettings(): Settings {
    const v = readJson(SETTINGS_KEY) as Partial<Settings> | null;
    return {
        ...(typeof v?.strategy === 'string' ? { strategy: v.strategy } : {}),
        preset: PRESETS.some((p) => p.value === v?.preset) ? v!.preset! : '3M',
        ...(typeof v?.from === 'string' ? { from: v.from } : {}),
        ...(typeof v?.to === 'string' ? { to: v.to } : {}),
        tab: v?.tab === 'trades' || v?.tab === 'report' ? v.tab : 'overview',
    };
}

const STYLE = `
/* The Trade panel's look: the panel's own surface, sunken blocks, the app's face. */
.vela-panel-body:has(> .zb) { padding:0; overflow:hidden; }
.vela-panel-body > .zj.zb { --zj-card:var(--vela-surface-sunken); display:flex; flex-direction:column; height:100%; min-height:0; font:13px/1.4 var(--vela-font, sans-serif); color:var(--vela-fg); font-variant-numeric:tabular-nums; }
.zb .zj-card { border:0; border-radius:10px; padding:12px; gap:10px; }
.zb .zj-label { min-height:18px; }
.zb-market { font-size:11px; padding:2px 8px; border-radius:999px; background:var(--vela-active); color:var(--vela-fg-bright); white-space:nowrap; }
.zb-head { display:flex; flex-direction:column; gap:8px; padding:12px 14px 0; }
.zb-line { display:flex; align-items:center; gap:6px; min-width:0; }
.zb-pick { all:unset; box-sizing:border-box; flex:1; min-width:0; display:flex; align-items:center; gap:6px; padding:6px 10px; border:1px solid var(--vela-border); border-radius:8px; cursor:pointer; font-weight:500; color:var(--vela-fg-bright); }
.zb-pick:hover, .zb-pick[aria-expanded='true'] { border-color:var(--vela-border-strong); }
.zb-pick:focus-visible, .zb-date:focus-visible { box-shadow:0 0 0 2px var(--vela-focus); }
.zb-pick > span:not(.vela-icon) { flex:1; text-align:left; overflow:hidden; text-overflow:ellipsis; white-space:nowrap; }
.zb-range [data-slot=toggle-group] { width:100%; }
.zb-range [data-slot=toggle-group-item] { flex:1; }
.zb-dates:where(:not([hidden])) { display:flex; }
.zb-dates { align-items:center; gap:6px; color:var(--vela-fg-muted); }
.zb-date { all:unset; box-sizing:border-box; flex:1; padding:5px 10px; border:1px solid var(--vela-border); border-radius:8px; cursor:pointer; font-size:12px; text-align:center; }
.zb-date:hover { border-color:var(--vela-border-strong); }
.zb-cal { background:var(--vela-surface-elev); color:var(--vela-fg); border-radius:8px; box-shadow:var(--vela-shadow); padding:10px 12px; user-select:none; }
.zb-status { display:flex; align-items:center; gap:6px; min-height:16px; font-size:11.5px; color:var(--vela-fg-muted); }
.zb-status::before { content:''; flex:none; width:6px; height:6px; border-radius:50%; background:var(--vela-fg-faint); }
.zb-status[data-kind=busy]::before { background:var(--vela-accent); animation:zb-pulse 1s ease-in-out infinite; }
.zb-status[data-kind=error] { color:var(--zj-loss); }
.zb-status[data-kind=error]::before { background:var(--zj-loss); }
@keyframes zb-pulse { 50% { opacity:.25; } }
.zb-tabs { padding:0 14px; }
.zb-page { flex:1; min-height:0; overflow:auto; padding:10px 14px 16px; }
.zb-page:where(:not([hidden])) { display:flex; flex-direction:column; gap:8px; }
.zb-hero-top { display:flex; align-items:flex-start; gap:8px; }
.zb-hero-top > div:first-child { flex:1; min-width:0; }
.zb-big { font-size:26px; font-weight:500; line-height:1.2; color:var(--vela-fg-bright); margin:2px 0; }
.zb-sub { font-size:12px; color:var(--vela-fg-muted); }
.zb-curve { height:170px; min-width:0; }
.zb-tiles { display:grid; grid-template-columns:repeat(2, minmax(0, 1fr)); gap:8px; }
.zb-tile .zb-v { font-size:17px; font-weight:500; color:var(--vela-fg-bright); }
.zb-tile .zb-v.zj-loss { color:var(--zj-loss); }
.zb-tile .zb-v.zj-profit { color:var(--zj-profit); }
.zb-returns { height:180px; min-width:0; }
.zb-legend { display:flex; flex-wrap:wrap; gap:4px 14px; margin-top:-4px; font-size:11.5px; color:var(--vela-fg-muted); }
.zb-legend i { display:inline-block; width:10px; height:0; border-top:2px dashed currentColor; margin-right:5px; vertical-align:middle; }
.zb-table { flex:1; min-height:0; padding:4px; }
.zb-empty { margin:auto; max-width:300px; text-align:center; color:var(--vela-fg-muted); font-size:12.5px; }
.zb-empty b { display:block; margin-bottom:4px; font-size:14px; font-weight:500; color:var(--vela-fg-bright); }
`;

/** Every `n`-th point, and always the last, when there are more than `max`. */
function thin<T>(points: readonly T[], max: number): T[] {
    if (points.length <= max) return [...points];
    const n = Math.ceil(points.length / max);
    return points.filter((_, i) => i % n === 0 || i === points.length - 1);
}

const isoDay = (t: number): string => new Date(t).toISOString().slice(0, 10);
const shortDate = (t: number): string => new Date(t).toLocaleDateString('en-GB', { day: 'numeric', month: 'short', year: 'numeric' });
const tfLabel = (tf: string): string => (/^\d+$/.test(tf) ? (Number(tf) % 60 === 0 ? `${Number(tf) / 60}h` : `${tf}m`) : tf);
const count = (n: number, one: string): string => `${n.toLocaleString('en-US')} ${one}${n === 1 ? '' : 's'}`;

/** The assumptions a result was run with, as the Report tab lists them. */
function assumptions(p: StrategyProps): Array<[string, string]> {
    const size = p.sizing === 'lots' ? `${p.size} lots` : p.sizing === 'equity' ? `${p.size}% of equity` : `${p.size}% risk`;
    const commission = !p.commission ? 'None' : p.commissionType === 'lot' ? `${money(p.commission)} per lot a side` : p.commissionType === 'percent' ? `${p.commission}% a side` : `${money(p.commission)} per order a side`;
    return [
        ['Initial capital', money(p.capital)],
        ['Order size', size],
        ['Pyramiding', count(p.pyramiding, 'position')],
        ['Leverage', `1:${p.leverage}`],
        ['Spread', p.spread === null ? 'The symbol’s' : `${p.spread} points`],
        ['Commission', commission],
        ['Slippage', p.slippage ? `${p.slippage} points` : 'None'],
    ];
}

/**
 * The Backtest panel in the right rail: test a saved strategy over a range of the chart's symbol
 * and timeframe, and read the result as figures, curves and a trade list. The test runs again
 * by itself when the range, the strategy, its code, its inputs or its properties change, using
 * the inputs and properties of the strategy on the chart in front. `specOf` gives the symbol's
 * trading details, as for the backtest a strategy shows on the chart.
 */
export function registerBacktestPanel(specOf?: SpecLookup): void {
    registerIcon(
        'desktop-backtest',
        '<svg viewBox="0 0 16 16" width="1em" height="1em" fill="none" stroke="currentColor" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round"><path d="M2.5 2.5v11h11"/><path d="m4.5 10 3-3.5 2 2 4-4.5"/></svg>',
    );
    registerIcon(
        'desktop-sliders',
        '<svg viewBox="0 0 16 16" width="1em" height="1em" fill="none" stroke="currentColor" stroke-width="1.2" stroke-linecap="round"><path d="M2.5 4.5h6m3 0h2M2.5 11.5h2m3 0h6"/><circle cx="10" cy="4.5" r="1.5"/><circle cx="6" cy="11.5" r="1.5"/></svg>',
    );
    registerSidePanel({
        id: BACKTEST_PANEL_ID,
        title: 'Backtest',
        icon: 'desktop-backtest',
        maximizable: true,
        width: 400,
        resizable: true,
        minWidth: 340,
        mount(ctx, body, header) {
            injectStyles('zentra-journal-style', JOURNAL_STYLE);
            injectStyles('zentra-backtest-style', STYLE);
            const runner = createScriptRunner();
            const settings = loadSettings();
            const save = () => writeJson(SETTINGS_KEY, settings);
            let chart: Vela | undefined;
            /** Bumped by every run: a stale run drops its result. */
            let runId = 0;
            let timer: ReturnType<typeof setTimeout> | undefined;
            /** A change came while the panel was closed: run when it opens. */
            let stale = true;
            let last: { report: BacktestReport; result: BacktestResult; props: StrategyProps } | null = null;
            let bars: { key: string; at: number; list: OHLCV[] } | null = null;
            /** The code of the strategy last tested, so a save of other scripts does not run it again. */
            let testedSource = '';
            let curveMode = 'equity';
            let offChart = () => {};

            // ---- header and controls ----
            const market = el('span', 'zb-market');
            header.slot.append(market);
            const pickText = el('span');
            const pick = el('button', { type: 'button', className: 'zb-pick', ariaLabel: 'Strategy' });
            pick.append(iconEl('desktop-script'), pickText, iconEl('chevron-down'));
            const menu = new DropdownMenu({ trigger: pick, host: ctx.host, items: [], minWidth: '220px', onSelect: (id) => choose(id) });
            const propsBtn = createButton({ icon: 'desktop-sliders', size: 'icon-sm', variant: 'outline', label: 'Inputs and properties', onClick: () => void openProps() });
            const presets = createToggleGroup({
                items: PRESETS.map(({ value, label: text }) => ({ value, label: text })),
                defaultValue: settings.preset,
                size: 'sm',
                label: 'Range',
                onValueChange: (v) => {
                    if (!v) return;
                    settings.preset = v;
                    save();
                    renderRange();
                    schedule();
                },
            });
            const fromBtn = el('button', { type: 'button', className: 'zb-date', ariaLabel: 'From' });
            const toBtn = el('button', { type: 'button', className: 'zb-date', ariaLabel: 'To' });
            const dates = el('div', 'zb-dates', fromBtn, '–', toBtn);
            const status = el('div', 'zb-status');

            // ---- overview ----
            const big = el('div', 'zb-big');
            const sub = el('div', 'zb-sub');
            const subTrades = el('div', 'zb-sub');
            const curveToggle = createToggleGroup({
                items: [
                    { value: 'equity', label: 'P&L' },
                    { value: 'drawdown', label: 'Drawdown' },
                ],
                defaultValue: 'equity',
                size: 'sm',
                label: 'Curve',
                onValueChange: (v) => {
                    if (!v) return;
                    curveMode = v;
                    renderCurve();
                },
            });
            const curve = createLineChart({ axes: true, xFormat: (x) => new Date(x).toLocaleDateString('en-GB', { day: '2-digit', month: 'short' }), yFormat: (y) => money(y), format: (p) => `${when(p.x)} · ${signed(p.y)}` });
            const tiles = el('div', 'zb-tiles');
            const overview = el(
                'div',
                'zb-page',
                card('', el('div', 'zb-hero-top', el('div', '', label('Net P&L'), big, sub, subTrades), curveToggle.el), el('div', 'zb-curve', curve.el)),
                tiles,
            );

            // ---- trades ----
            /** Per trade: its number in opening order and why it closed. */
            const meta = new Map<string, { n: number; reason: string }>();
            const columns: DataTableColumn<JournalTrade>[] = [
                { id: 'n', header: '#', align: 'end', width: '36px', cell: (t) => String(meta.get(t.key)?.n ?? ''), sort: (t) => t.openedAt },
                { id: 'side', header: 'Side', cell: sideLabel, sort: (t) => t.direction },
                { id: 'opened', header: 'Entry', cell: (t) => when(t.openedAt), sort: (t) => t.openedAt },
                // Net before the details: in a narrow panel the rest scrolls sideways.
                { id: 'net', header: 'Net', align: 'end', cell: (t) => signed(t.net), sort: (t) => t.net, tone: (t) => tone(t.net) },
                { id: 'entry', header: 'Price', align: 'end', cell: (t) => price(t.entry) },
                { id: 'exit', header: 'Exit', align: 'end', cell: (t) => price(t.exit) },
                { id: 'reason', header: '', cell: (t) => meta.get(t.key)?.reason.toUpperCase() ?? '', tone: () => 'muted' },
                { id: 'lots', header: 'Lots', align: 'end', cell: (t) => price(t.volume), sort: (t) => t.volume },
                { id: 'hold', header: 'Held', align: 'end', cell: (t) => duration(t.closedAt - t.openedAt), sort: (t) => t.closedAt - t.openedAt },
            ];
            const table = createDataTable<JournalTrade>({ columns, rowKey: (t) => t.key, sort: { column: 'opened', dir: 'desc' }, onRowClick: (t) => reveal(t), empty: () => el('div', 'zj-empty', 'No closed trades in this range.') });
            const tradesPage = el('div', 'zb-page', card('zb-table', table.el));

            // ---- report ----
            const breakdownRows = el('div', 'zj-rows');
            const returns = createBarChart({ axes: true, yFormat: (v) => String(v), format: (d) => `${d.label} · ${count(d.value, 'trade')}`, slantLabels: true });
            const legend = el('div', 'zb-legend');
            const assumedRows = el('div', 'zj-rows');
            const reportPage = el('div', 'zb-page', card('', label('Breakdown'), breakdownRows), card('', label('Returns distribution'), legend, el('div', 'zb-returns', returns.el)), card('', label('Account and costs'), assumedRows));

            const empty = el('div', 'zb-empty');
            const pages: Record<Tab, HTMLElement> = { overview, trades: tradesPage, report: reportPage };
            const tabs = createTabs({
                items: [
                    { value: 'overview', label: 'Overview' },
                    { value: 'trades', label: 'Trades' },
                    { value: 'report', label: 'Report' },
                ],
                defaultValue: settings.tab,
                variant: 'line',
                className: 'zb-tabs',
                onValueChange: (v) => {
                    settings.tab = v as Tab;
                    save();
                    showPage();
                },
            });
            for (const [value, page] of Object.entries(pages)) tabs.panel(value, page);
            const head = el('div', 'zb-head', el('div', 'zb-line', pick, propsBtn.el), el('div', 'zb-range', presets.el), dates, status);
            body.append(el('div', 'zj zb', head, tabs.el, overview, tradesPage, reportPage, empty));

            const showPage = () => {
                const has = last !== null;
                empty.hidden = has;
                tabs.el.hidden = !has;
                for (const [value, page] of Object.entries(pages)) page.hidden = !has || value !== settings.tab;
            };
            const setStatus = (text: string, kind: 'info' | 'busy' | 'error' = 'info') => {
                status.textContent = text;
                status.dataset.kind = kind;
            };
            const setEmpty = (title: string, text: string) => {
                empty.replaceChildren(el('b', '', title), text);
            };
            const strategies = () => scriptStore.list().filter((s) => isStrategy(s.source));
            const current = () => (settings.strategy ? scriptStore.get(settings.strategy) : undefined);

            /** The range asked for: the preset's months back from now, or the two custom days (to included). */
            const range = (): { from: number; to: number } => {
                const now = Date.now();
                const preset = PRESETS.find((p) => p.value === settings.preset) ?? PRESETS[1];
                if (preset.months) {
                    const from = new Date(now);
                    from.setMonth(from.getMonth() - preset.months);
                    return { from: from.getTime(), to: now };
                }
                const from = settings.from ? Date.parse(`${settings.from}T00:00:00`) : now - 90 * DAY;
                const to = settings.to ? Date.parse(`${settings.to}T00:00:00`) + DAY - 1 : now;
                return { from: Math.min(from, to), to: Math.max(from, to) };
            };

            const renderRange = () => {
                const r = range();
                dates.hidden = settings.preset !== 'custom';
                fromBtn.textContent = shortDate(r.from);
                toBtn.textContent = shortDate(r.to);
            };
            const pickDate = (anchor: HTMLElement, key: 'from' | 'to') => {
                const pop = new Popover({
                    trigger: anchor,
                    host: ctx.host,
                    className: 'zb-cal',
                    sideOffset: 4,
                    content: (box) => {
                        const r = range();
                        const picker = new DatePicker({
                            value: isoDay(key === 'from' ? r.from : r.to),
                            onPick: (iso) => {
                                pop.hide();
                                settings[key] = iso;
                                // The other end keeps what it showed, so a custom range starts from the preset's.
                                const other = key === 'from' ? 'to' : 'from';
                                settings[other] ??= isoDay(other === 'from' ? r.from : r.to);
                                save();
                                renderRange();
                                schedule();
                            },
                        });
                        box.append(picker.el);
                    },
                });
                pop.show();
            };
            fromBtn.addEventListener('click', () => pickDate(fromBtn, 'from'));
            toBtn.addEventListener('click', () => pickDate(toBtn, 'to'));

            const renderPicker = () => {
                const list = strategies();
                const s = current();
                pickText.textContent = s?.name || (s ? 'Untitled strategy' : list.length ? 'Pick a strategy' : 'No strategies yet');
                menu.setItems(
                    list.length
                        ? list.map((x) => ({ id: x.id, label: x.name || 'Untitled strategy', checked: x.id === settings.strategy }))
                        : [{ id: 'none', label: 'Write one in the Script panel: New strategy', disabled: true }],
                );
                propsBtn.setDisabled(!s || !chart);
            };
            const choose = (id: string) => {
                if (!scriptStore.get(id) || id === settings.strategy) return;
                settings.strategy = id;
                save();
                renderPicker();
                schedule();
            };
            const renderMarket = () => {
                market.textContent = chart ? `${chart.market.symbol ?? ''} · ${tfLabel(chart.market.timeframe ?? '')}` : '';
                renderPicker();
            };

            /** Defaults to the strategy on the chart in front when none was picked yet. */
            const preferChart = () => {
                if (settings.strategy && scriptStore.get(settings.strategy)) return;
                const onChart = strategies().find((s) => chart && scriptOnChart(ctx as WidgetContext, s.id));
                settings.strategy = (onChart ?? strategies()[0])?.id;
            };

            /** The strategy's settings live with it on the chart: add it there first when it is not. */
            const openProps = async () => {
                const s = current();
                if (!s || !chart) return;
                if (!scriptOnChart(ctx as WidgetContext, s.id)) {
                    const { error } = await runOnChart(ctx as WidgetContext, s);
                    if (error) {
                        setStatus(error.message, 'error');
                        return;
                    }
                }
                chart.renderer.openIndicatorSettings(scriptIndicatorId(s.id));
            };

            const tile = (name: string, value: string, note: string, cls = ''): HTMLElement => card('zb-tile', label(name), el('div', `zb-v ${cls}`.trim(), value), el('div', 'zb-sub', note));
            const row = (name: string, value: string, cls = ''): HTMLElement => el('div', 'zj-row', el('span', '', name), el('b', cls, value));

            const renderCurve = () => {
                if (last) curve.setData(thin(curveMode === 'equity' ? last.report.equity : last.report.drawdown, CURVE_POINTS));
            };

            const renderReport = (from: number, to: number) => {
                if (!last) return;
                const { report: r, props: p } = last;
                const s = r.stats;
                big.textContent = signed(s.net);
                big.className = `zb-big ${toneClass(s.net)}`.trim();
                sub.textContent = `${r.netPct >= 0 ? '+' : '−'}${(Math.abs(r.netPct) * 100).toFixed(2)}% of ${money(p.capital)} · ${shortDate(from)} – ${shortDate(to)}`;
                subTrades.textContent = `${count(s.trades, 'trade')} (${s.wins}W / ${s.losses}L)${s.expectancy === null ? '' : ` · ${signed(s.expectancy)} a trade`}`;
                renderCurve();
                tiles.replaceChildren(
                    tile('Win rate', pct(s.winRate), `${s.wins} of ${count(s.trades, 'trade')}`),
                    tile('Profit factor', ratio(s.profitFactor), `${money(r.grossProfit)} won · ${money(r.grossLoss)} lost`),
                    tile('Max drawdown', r.maxDrawdown ? `−${money(r.maxDrawdown)}` : money(0), `${(r.maxDrawdownPct * 100).toFixed(2)}% from the high`, r.maxDrawdown > 0 ? 'zj-loss' : ''),
                    tile('Commission', money(last.result.costs), p.commission ? `${s.trades ? money(last.result.costs / s.trades) : money(0)} a trade` : 'None set in Properties'),
                );
                const sideRow = (key: 'Long' | 'Short') => {
                    const b = r.sides.find((x) => x.key === key);
                    return row(key, b ? `${signed(b.net)} · ${b.trades} (${Math.round((b.wins / b.trades) * 100)}% won)` : '—', b ? toneClass(b.net) : '');
                };
                breakdownRows.replaceChildren(
                    row('Gross profit', money(r.grossProfit), r.grossProfit ? 'zj-profit' : ''),
                    row('Gross loss', r.grossLoss ? `−${money(r.grossLoss)}` : money(0), r.grossLoss ? 'zj-loss' : ''),
                    row('Average win', s.avgWin === null ? '—' : signed(s.avgWin)),
                    row('Average loss', s.avgLoss === null ? '—' : signed(s.avgLoss)),
                    row('Longest streaks', `${s.longestWinStreak} won · ${s.longestLossStreak} lost`),
                    row('Average hold', duration(s.avgHoldMs)),
                    sideRow('Long'),
                    sideRow('Short'),
                );
                const ink = (t: 'profit' | 'loss') => `var(--zj-${t})`;
                returns.setData(
                    r.returns,
                    r.returnMarkers.map((m) => ({ at: m.at, color: ink(m.tone) })),
                );
                legend.replaceChildren(
                    ...r.returnMarkers.map((m) => {
                        const avg = m.tone === 'loss' ? s.avgLoss : s.avgWin;
                        const span = el('span', '', el('i'), `Average ${m.tone === 'loss' ? 'loss' : 'win'} ${avg === null ? '' : `${((avg / p.capital) * 100).toFixed(2)}%`}`);
                        span.style.color = ink(m.tone);
                        return span;
                    }),
                );
                assumedRows.replaceChildren(...assumptions(p).map(([name, value]) => row(name, value)));
                meta.clear();
                const comments = new Map(last.result.trades.map((t) => [`backtest#${t.id}`, t.exit?.comment ?? '']));
                [...r.trades].sort((a, b) => a.openedAt - b.openedAt).forEach((t, i) => meta.set(t.key, { n: i + 1, reason: comments.get(t.key) ?? '' }));
                table.setRows(r.trades);
                tabs.setCount('trades', s.trades || null);
                showPage();
            };

            /** Move the chart to a trade, with room on both sides. */
            const reveal = (t: JournalTrade) => {
                if (!chart) return;
                const bar = timeframeToMs(chart.market.timeframe ?? '60') || 60_000;
                const pad = Math.max(30 * bar, (t.closedAt - t.openedAt) / 2);
                chart.setVisibleRange({ from: t.openedAt - pad, to: t.closedAt + pad });
            };

            /** Run again once changes settle; a closed panel runs when it opens. */
            const schedule = () => {
                clearTimeout(timer);
                timer = setTimeout(() => {
                    // Checked when the wait ends: the panel shows only after it is told it opens.
                    stale = !body.isConnected || body.getClientRects().length === 0;
                    if (!stale) void run();
                }, RERUN_DELAY_MS);
            };

            const run = async () => {
                const target = chart;
                const script = current();
                const id = (runId += 1);
                const fresh = () => id === runId;
                if (!script || !target) {
                    last = null;
                    setStatus(strategies().length ? 'Pick a strategy to test.' : 'No strategies yet.');
                    setEmpty('Backtest a strategy', strategies().length ? 'Pick a strategy and a range. The test uses the chart’s symbol and timeframe, and runs again when you change either.' : 'Write a strategy in the Script panel with New strategy, then pick it here.');
                    showPage();
                    return;
                }
                const symbol = target.market.symbol ?? '';
                const tf = target.market.timeframe ?? '60';
                const resolved = target.data.resolve(symbol);
                const provider = resolved && target.data.providerInstance(resolved.provider);
                if (!resolved || !provider) {
                    setStatus(`No data provider serves ${symbol}.`, 'error');
                    return;
                }
                const { from, to } = range();
                const step = timeframeToMs(tf) || 60_000;
                const handle = scriptOnChart(ctx as WidgetContext, script.id);
                const inputs: Record<string, InputValue> = handle?.inputValues() ?? {};
                const propValues: Record<string, InputValue> = handle?.propValues() ?? {};
                try {
                    const key = `${symbol}|${tf}|${isoDay(from)}|${isoDay(to)}`;
                    if (!bars || bars.key !== key || Date.now() - bars.at > BARS_FRESH_MS) {
                        setStatus(`Loading ${symbol} ${tfLabel(tf)} from ${shortDate(from)}…`, 'busy');
                        const list = (await provider.getBars(resolved.ticker, tf, { from: from - WARM_UP_BARS * step, to })).filter((b) => b.time <= to);
                        if (!fresh()) return;
                        bars = { key, at: Date.now(), list };
                    }
                    const loaded = bars.list;
                    const traded = loaded.filter((b) => b.time >= from).length;
                    if (!traded) throw new Error(`No ${symbol} bars between ${shortDate(from)} and ${shortDate(to)}.`);
                    setStatus(`Testing ${script.name || 'the strategy'} over ${count(traded, 'bar')}…`, 'busy');
                    const out = await runner.run(script.source, loaded, inputs);
                    if (!fresh()) return;
                    if (!out.target || !out.strategy) throw new Error(`${script.name || 'This script'} is not a strategy: it never calls target().`);
                    const spec = (await specOf?.(symbol).catch(() => undefined)) ?? fallbackSpec(symbol, loaded);
                    if (!fresh()) return;
                    const props = strategyProps(propValues, out.strategy.volume);
                    const result = runBacktest(loaded, out.target, { spec, props, start: from });
                    testedSource = script.source;
                    const first = Math.max(from, loaded[0]!.time);
                    last = { result, props, report: backtestReport(result, props.capital, symbol) };
                    renderReport(first, to);
                    const refused = result.refused.length ? ` · ${count(result.refused.length, 'order')} refused: ${result.refused[0]!.reason}` : '';
                    const settingsNote = handle ? '' : ' · default inputs and properties';
                    setStatus(`${count(traded, 'bar')} · updated ${new Date().toLocaleTimeString('en-GB', { hour: '2-digit', minute: '2-digit' })}${settingsNote}${refused}`, refused ? 'error' : 'info');
                } catch (err) {
                    if (fresh()) setStatus(err instanceof Error ? err.message : String(err), 'error');
                }
            };

            const watch = (next: Vela) => {
                const offMarket = next.on('market:changed', () => {
                    renderMarket();
                    schedule();
                });
                // Inputs and properties of the strategy on this chart: the test follows them.
                const offInputs = next.on('indicator:inputs', ({ id }: { id: string }) => {
                    if (settings.strategy && id === scriptIndicatorId(settings.strategy)) schedule();
                });
                return () => {
                    offMarket();
                    offInputs();
                };
            };

            const take = (req: { id: string } | undefined) => {
                if (req) choose(req.id);
            };
            const offBacktest = scriptStore.onBacktest(() => take(scriptStore.takeBacktest()));
            const offStore = scriptStore.on(() => {
                renderPicker();
                const s = current();
                if (s && s.source !== testedSource) schedule();
            });
            take(scriptStore.takeBacktest());
            renderRange();
            renderPicker();
            setEmpty('Backtest a strategy', 'Loading…');
            showPage();
            return {
                onChart(next) {
                    chart = next;
                    offChart();
                    offChart = watch(next);
                    preferChart();
                    renderMarket();
                    schedule();
                },
                onOpen: () => {
                    renderMarket();
                    if (stale || !last) schedule();
                },
                destroy() {
                    runId += 1;
                    clearTimeout(timer);
                    offChart();
                    offBacktest();
                    offStore();
                    menu.destroy();
                    curve.destroy();
                    returns.destroy();
                    table.destroy();
                    presets.destroy();
                    curveToggle.destroy();
                    tabs.destroy();
                    propsBtn.destroy?.();
                },
            };
        },
    });
}
