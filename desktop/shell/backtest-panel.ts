import { registerIcon, registerSidePanel, type InputSchema, type InputValue, type OHLCV, type WidgetContext } from '../../src/plugin';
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
import { createSwitch } from '@luxalgo/vela-ui/switch';
import { createTabs } from '@luxalgo/vela-ui/tabs';
import { createToggleGroup } from '@luxalgo/vela-ui/toggle-group';
import { iconEl } from '@luxalgo/vela-ui/icons';
import { el } from '../lib/dom';
import { money } from '../lib/format';
import { readJson, writeJson } from '../lib/storage';
import type { BacktestReport } from '../algo/backtest-report';
import {
    BacktestCancelledError,
    createBacktestRunner,
    type BacktestRunDetail,
    type SweepRunSummary,
} from '../algo/backtest-runner';
import type { StrategyProps } from '../algo/properties';
import {
    axisLength,
    choiceOptions,
    isChoiceSweepable,
    isNumericSweepable,
    RANKINGS,
    rankRuns,
    retainTopRuns,
    sweepable,
    sweepCount,
    TOP_K_PER_METRIC,
    WARN_RUNS,
    type RankBy,
    type SweepAxis,
    type SweepRange,
} from '../algo/sweep';
import { fallbackSpec, type SpecLookup } from '../indicators/script/engine';
import type { JournalTrade } from '../journal/model';
import { STYLE as JOURNAL_STYLE, card, duration, label, pct, price, ratio, sideLabel, signed, tone, toneClass, when } from '../journal/ui';
import type { PaperSpec } from '../replay/paper';
import { BACKTEST_PANEL_ID } from './script-panel';
import { runOnChart, scriptOnChart } from './script-library';
import { isStrategy, scriptIndicatorId, scriptStore } from './script-store';

const SETTINGS_KEY = 'zentra.backtest';
/** Bars loaded before the range so the script's averages and levels are settled when trading starts. */
const WARM_UP_BARS = 300;
/** More points than this in the curve are thinned: the chart has fewer pixels than that. */
const CURVE_POINTS = 1500;
/** Loaded bars are used again for this long when only the strategy or its properties change. */
const BARS_FRESH_MS = 5 * 60_000;
/** Maximum bar datasets retained in memory so multi-symbol sweeps never bloat the renderer heap. */
const MAX_BARS_CACHE = 4;
/** Maximum non-best run details retained in memory when inspecting individual runs. */
const MAX_DETAIL_CACHE = 4;
/** Maximum rows rendered in the "Show more runs" table so huge sweeps never lag the DOM. */
const MAX_DISPLAY_RUNS = TOP_K_PER_METRIC;
const DAY = 86_400_000;

const TIMEFRAME_CHOICES = ['1', '3', '5', '15', '30', '45', '60', '120', '180', '240', 'D', 'W'] as const;

const PRESETS = [
    { value: '1M', label: '1M', name: 'Last month', months: 1 },
    { value: '3M', label: '3M', name: 'Last 3 months', months: 3 },
    { value: '6M', label: '6M', name: 'Last 6 months', months: 6 },
    { value: '1Y', label: '1Y', name: 'Last year', months: 12 },
    { value: 'custom', label: 'Custom', name: 'Custom range', months: 0 },
] as const;

type Tab = 'overview' | 'trades' | 'report';

interface SweepConfig {
    on: boolean;
    ranges: Record<string, SweepRange>;
    /** Selected discrete values for choice (`options`) and `bool` inputs. */
    choices?: Record<string, InputValue[]>;
}

interface Settings {
    strategy?: string;
    preset: string;
    /** The custom range, `YYYY-MM-DD`. */
    from?: string;
    to?: string;
    tab: Tab;
    rankBy: RankBy;
    /** Custom symbols to backtest; empty follows the active chart's symbol. */
    symbols: string[];
    /** Custom timeframes to backtest; empty follows the active chart's timeframe. */
    timeframes: string[];
    /** Per strategy: whether it is tested over several inputs, and each input's range or choices. */
    sweep: Record<string, SweepConfig>;
}

function loadSettings(): Settings {
    const v = readJson(SETTINGS_KEY) as Partial<Settings> | null;
    const strList = (raw: unknown): string[] => (Array.isArray(raw) ? raw.filter((x): x is string => typeof x === 'string' && x.length > 0) : []);
    return {
        ...(typeof v?.strategy === 'string' ? { strategy: v.strategy } : {}),
        preset: PRESETS.some((p) => p.value === v?.preset) ? v!.preset! : '3M',
        ...(typeof v?.from === 'string' ? { from: v.from } : {}),
        ...(typeof v?.to === 'string' ? { to: v.to } : {}),
        tab: v?.tab === 'trades' || v?.tab === 'report' ? v.tab : 'overview',
        rankBy: RANKINGS.some((r) => r.value === v?.rankBy) ? v!.rankBy! : 'net',
        symbols: strList(v?.symbols),
        timeframes: strList(v?.timeframes),
        sweep: v?.sweep && typeof v.sweep === 'object' ? v.sweep : {},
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
.zb-pick:focus-visible, .zb-date:focus-visible, .zb-chip:focus-visible { box-shadow:0 0 0 2px var(--vela-focus); }
.zb-pick > span:not(.vela-icon) { flex:1; text-align:left; overflow:hidden; text-overflow:ellipsis; white-space:nowrap; }
.zb-drop { all:unset; box-sizing:border-box; flex:none; align-items:center; gap:4px; padding:6px 8px 6px 10px; border:1px solid var(--vela-border); border-radius:8px; cursor:pointer; font-size:12.5px; color:var(--vela-fg-bright); white-space:nowrap; }
.zb-drop:where(:not([hidden])) { display:flex; }
.zb-drop[hidden] { display:none; }
.zb-drop:hover, .zb-drop[aria-expanded='true'] { border-color:var(--vela-border-strong); }
.zb-drop:focus-visible { box-shadow:0 0 0 2px var(--vela-focus); }
.zb-drop.zb-small { padding:2px 6px 2px 8px; border-radius:6px; font-size:11.5px; font-weight:400; letter-spacing:0; text-transform:none; }
.zb-market-pick { flex:1; min-width:0; font-weight:400; font-size:12px; padding:5px 8px; }
.zb-tf-pick { flex:none; font-size:12px; padding:5px 8px; max-width:130px; overflow:hidden; }
.zb-tf-pick > span:not(.vela-icon) { overflow:hidden; text-overflow:ellipsis; white-space:nowrap; }
.zb-pop { background:var(--vela-surface-elev); color:var(--vela-fg); border:1px solid var(--vela-border); border-radius:10px; box-shadow:var(--vela-shadow); padding:8px; display:flex; flex-direction:column; gap:8px; width:260px; font:12.5px/1.4 var(--vela-font, sans-serif); }
.zb-tf-pop { width:232px; }
.zb-pop-top { display:flex; align-items:center; gap:6px; }
.zb-pop-title { flex:1; font-weight:500; color:var(--vela-fg-bright); }
.zb-pop-search { box-sizing:border-box; flex:1; min-width:0; padding:5px 8px; border:1px solid var(--vela-border); border-radius:6px; background:var(--vela-surface-sunken); color:var(--vela-fg-bright); font:inherit; font-size:12px; }
.zb-pop-search:focus { outline:none; border-color:var(--vela-accent); }
.zb-pop-reset { all:unset; flex:none; padding:4px 7px; border-radius:6px; cursor:pointer; font-size:11.5px; color:var(--vela-fg-muted); }
.zb-pop-reset:hover { background:var(--vela-hover); color:var(--vela-fg-bright); }
.zb-pop-tags:where(:not([hidden])) { display:flex; }
.zb-pop-tags { flex-wrap:wrap; gap:4px; }
.zb-pop-tag { all:unset; display:inline-flex; align-items:center; gap:4px; padding:2px 7px; border-radius:999px; background:color-mix(in srgb, var(--vela-accent) 18%, transparent); color:var(--vela-fg-bright); font-size:11.5px; cursor:pointer; }
.zb-pop-tag:hover { background:color-mix(in srgb, var(--vela-accent) 28%, transparent); }
.zb-pop-list { display:flex; flex-direction:column; max-height:210px; overflow-y:auto; gap:2px; }
.zb-pop-item { all:unset; box-sizing:border-box; display:flex; align-items:center; gap:8px; width:100%; padding:5px 7px; border-radius:6px; cursor:pointer; }
.zb-pop-item:hover { background:var(--vela-hover); }
.zb-pop-item[aria-selected='true'] { background:color-mix(in srgb, var(--vela-accent) 14%, transparent); color:var(--vela-fg-bright); }
.zb-pop-check { flex:none; width:14px; height:14px; border:1px solid var(--vela-border-strong); border-radius:4px; display:inline-flex; align-items:center; justify-content:center; font-size:10px; }
.zb-pop-item[aria-selected='true'] .zb-pop-check { background:var(--vela-accent); border-color:var(--vela-accent); color:#fff; }
.zb-pop-sym { font-weight:500; color:var(--vela-fg-bright); white-space:nowrap; }
.zb-pop-desc { flex:1; min-width:0; overflow:hidden; text-overflow:ellipsis; white-space:nowrap; font-size:11px; color:var(--vela-fg-muted); text-align:right; }
.zb-pop-empty { padding:12px 6px; text-align:center; font-size:11.5px; color:var(--vela-fg-muted); }
.zb-tf-grid { display:grid; grid-template-columns:repeat(4, minmax(0, 1fr)); gap:4px; }
.zb-chip { all:unset; box-sizing:border-box; display:inline-flex; align-items:center; justify-content:center; padding:3px 7px; border:1px solid var(--vela-border); border-radius:6px; background:var(--vela-surface-elev); color:var(--vela-fg-muted); font:inherit; font-size:11.5px; cursor:pointer; white-space:nowrap; }
.zb-chip:hover { border-color:var(--vela-border-strong); color:var(--vela-fg-bright); }
.zb-chip[aria-pressed='true'] { background:color-mix(in srgb, var(--vela-accent) 18%, transparent); border-color:var(--vela-accent); color:var(--vela-fg-bright); font-weight:500; }
.zb-chips { grid-column:2 / -1; display:flex; flex-wrap:wrap; gap:4px; }
.zb-sweep { display:flex; flex-direction:column; gap:8px; padding:8px 10px; border-radius:10px; background:var(--vela-surface-sunken); }
.zb-sweep-head { display:flex; align-items:center; justify-content:space-between; gap:8px; font-size:12.5px; }
.zb-sweep-rows:where(:not([hidden])) { display:grid; }
.zb-sweep-rows { grid-template-columns:minmax(0, 1fr) repeat(3, 60px); gap:4px 6px; align-items:center; font-size:12px; }
.zb-sweep-rows > span { overflow:hidden; text-overflow:ellipsis; white-space:nowrap; color:var(--vela-fg-muted); }
.zb-sweep-rows > .zb-col { font-size:10.5px; letter-spacing:.06em; text-transform:uppercase; }
.zb-sweep-rows > .zb-col-wide { grid-column:2 / -1; }
.zb-num { box-sizing:border-box; width:100%; min-width:0; padding:3px 6px; border:1px solid var(--vela-border); border-radius:6px; background:var(--vela-surface-elev); color:var(--vela-fg-bright); font:inherit; font-size:12px; }
.zb-num:focus { outline:none; border-color:var(--vela-accent); }
.zb-num::placeholder { color:var(--vela-fg-faint); }
.zb-sweep-note { font-size:11.5px; color:var(--vela-fg-muted); }
.zb-sweep-note[data-kind=warn] { color:var(--vela-warning, #e5a00d); }
.zb-sweep-note[data-kind=error] { color:var(--zj-loss); }
.zb-best { display:flex; flex-wrap:wrap; gap:4px; }
.zb-best span { padding:2px 8px; border-radius:999px; background:var(--vela-surface-elev); font-size:11.5px; }
.zb-runs-list { overflow-x:auto; }
.zb-runs-list table { width:100%; border-collapse:collapse; font-size:12px; }
.zb-runs-list th { padding:4px; text-align:right; font-size:10.5px; font-weight:500; color:var(--vela-fg-muted); white-space:nowrap; }
.zb-runs-list td { padding:4px; text-align:right; border-top:1px solid var(--vela-border); white-space:nowrap; }
.zb-runs-list :is(th, td):first-child { text-align:left; }
.zb-runs-list tbody tr { cursor:pointer; }
.zb-runs-list tbody tr:hover { background:var(--vela-hover); }
.zb-runs-list tbody tr[data-selected] { background:color-mix(in srgb, var(--vela-accent) 14%, transparent); }
.zb-sym-cell { display:flex; flex-direction:column; gap:1px; text-align:left; }
.zb-sym-name { display:flex; align-items:center; gap:5px; font-weight:500; color:var(--vela-fg-bright); }
.zb-sym-tf { font-size:10.5px; font-weight:400; padding:0 5px; border-radius:4px; background:var(--vela-surface-elev); color:var(--vela-fg-muted); }
.zb-sym-sub { font-size:10.5px; color:var(--vela-fg-muted); max-width:105px; overflow:hidden; text-overflow:ellipsis; white-space:nowrap; }
.zb-sym-err { color:var(--zj-loss); font-size:11px; text-align:right; }
.zb-dates:where(:not([hidden])) { display:flex; }
.zb-dates { align-items:center; gap:6px; color:var(--vela-fg-muted); }
.zb-date { all:unset; box-sizing:border-box; flex:1; padding:5px 10px; border:1px solid var(--vela-border); border-radius:8px; cursor:pointer; font-size:12px; text-align:center; }
.zb-date:hover { border-color:var(--vela-border-strong); }
.zb-cal { background:var(--vela-surface-elev); color:var(--vela-fg); border-radius:8px; box-shadow:var(--vela-shadow); padding:10px 12px; user-select:none; }
.zb-status { display:flex; align-items:center; gap:6px; min-height:16px; font-size:11.5px; color:var(--vela-fg-muted); }
.zb-status::before { content:''; flex:none; width:6px; height:6px; border-radius:50%; background:var(--vela-fg-faint); }
.zb-status[data-kind=busy]::before { background:var(--vela-accent); animation:zb-pulse 1s ease-in-out infinite; }
.zb-status[data-kind=warn] { color:var(--vela-warning, #e5a00d); }
.zb-status[data-kind=warn]::before { background:var(--vela-warning, #e5a00d); }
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

const isoDay = (t: number): string => new Date(t).toISOString().slice(0, 10);
const shortDate = (t: number): string => new Date(t).toLocaleDateString('en-GB', { day: 'numeric', month: 'short', year: 'numeric' });
const tfLabel = (tf: string): string => (/^\d+$/.test(tf) ? (Number(tf) % 60 === 0 ? `${Number(tf) / 60}h` : `${tf}m`) : tf);
const displaySymbol = (sym: string): string => sym.replace(/^[^:]*:/, '');
const count = (n: number, one: string): string => `${n.toLocaleString('en-US')} ${one}${n === 1 ? '' : 's'}`;
const valueText = (v: InputValue): string => (typeof v === 'boolean' ? (v ? 'True' : 'False') : String(v));
function formatEta(ms: number): string {
    const secs = Math.max(1, Math.round(ms / 1000));
    if (secs < 60) return `~${secs}s left`;
    const mins = Math.floor(secs / 60);
    const rem = secs % 60;
    return rem ? `~${mins}m ${rem}s left` : `~${mins}m left`;
}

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

interface MarketRun extends SweepRunSummary {
    symbol: string;
    timeframe: string;
    cacheKey: string;
    barsKey: string;
    from: number;
    to: number;
    first: number;
    traded: number;
    spec: PaperSpec;
}

interface SymbolGroup {
    symbol: string;
    /** Total runs evaluated for this symbol (may exceed `runs.length` when Top-K pruning applies). */
    totalTested: number;
    /** Retained top runs for this symbol across tested timeframes and inputs, ranked best-first. */
    runs: MarketRun[];
    /** Error when no run succeeded for this symbol. */
    error?: string;
}

interface CompletedTestContext {
    source: string;
    propValues: Record<string, InputValue>;
    props: StrategyProps;
    settingsNote: string;
    timeframes: string[];
}

/**
 * The Backtest panel in the right rail: test a saved strategy over one or more symbols,
 * timeframes and input combinations, and read the result as figures, curves and a trade list.
 * Tests run on demand when the user clicks Run (and cancel immediately on Stop), off the main
 * thread in a dedicated worker, keeping only scalar ranking figures per combination so sweeps
 * stay fast and bounded in memory.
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
    registerIcon(
        'desktop-backtest-play',
        '<svg viewBox="0 0 16 16" width="1em" height="1em" fill="none" stroke="currentColor" stroke-width="1.2" stroke-linejoin="round"><path d="M4.5 3v10l8.5-5z"/></svg>',
    );
    registerIcon(
        'desktop-backtest-stop',
        '<svg viewBox="0 0 16 16" width="1em" height="1em" fill="currentColor"><rect x="4" y="4" width="8" height="8" rx="1.2"/></svg>',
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
            const runner = createBacktestRunner();
            const settings = loadSettings();
            const save = () => writeJson(SETTINGS_KEY, settings);
            let chart: Vela | undefined;
            /** Bumped by every run or stop: stale async steps drop their work. */
            let runId = 0;
            /** Bumped whenever the user switches to a different run's details. */
            let detailId = 0;
            let busy = false;
            let last: { report: BacktestReport; costs: number; refused: Array<{ time: number; reason: string }>; exitReasons: Array<[string, string]>; props: StrategyProps; symbol: string; timeframe: string } | null = null;
            /** Bounded LRU cache of loaded bar lists, keyed by `symbol|tf|fromDay|toDay`. */
            const barsCache = new Map<string, { at: number; list: OHLCV[] }>();
            let curveMode = 'equity';
            let offChart = () => {};
            /** Per-symbol results from the last test, ranked best-first by each symbol's winning run. */
            let symbolGroups: SymbolGroup[] = [];
            let shownSymbol = '';
            let shownRun = 0;
            let sweptKeys: string[] = [];
            let testContext: CompletedTestContext | null = null;
            /** Winning run details (one per symbol/timeframe best) + small LRU for clicked non-best runs. */
            const bestDetails = new Map<string, BacktestRunDetail>();
            const detailCache = new Map<string, BacktestRunDetail>();
            /** Snapshot of settings/code/market for the currently displayed result. */
            let testedKey = '';
            let testedStatus: { text: string; kind: 'info' | 'error' } = { text: '', kind: 'info' };
            /** The inputs of the picked strategy's code, for the sweep controls. */
            let schema: { source: string; inputs: InputSchema[] } = { source: '', inputs: [] };
            /** Prevents rebuilding sweep <input> DOM elements while the user is typing in them. */
            let sweepRenderedKey = '';

            // ---- header and controls ----
            const market = el('span', 'zb-market');
            header.slot.append(market);
            const pickText = el('span');
            const pick = el('button', { type: 'button', className: 'zb-pick', ariaLabel: 'Strategy' });
            pick.append(iconEl('desktop-script'), pickText, iconEl('chevron-down'));
            const menu = new DropdownMenu({ trigger: pick, host: ctx.host, items: [], minWidth: '220px', onSelect: (id) => choose(id) });
            const propsBtn = createButton({ icon: 'desktop-sliders', size: 'icon-sm', variant: 'outline', label: 'Inputs and properties', onClick: () => void openProps() });
            const rangeText = el('span');
            const rangeBtn = el('button', { type: 'button', className: 'zb-drop', ariaLabel: 'Range' });
            rangeBtn.append(rangeText, iconEl('chevron-down'));
            const rangeMenu = new DropdownMenu({
                trigger: rangeBtn,
                host: ctx.host,
                items: [],
                minWidth: '160px',
                onSelect: (v) => {
                    if (v === settings.preset) return;
                    settings.preset = v;
                    save();
                    renderRange();
                    syncStatus();
                },
            });
            const runBtn = createButton({ text: 'Run', icon: 'desktop-backtest-play', variant: 'default', size: 'sm', onClick: () => void run() });
            const stopBtn = createButton({ text: 'Stop', icon: 'desktop-backtest-stop', variant: 'destructive', size: 'sm', onClick: () => stopRun() });
            stopBtn.el.hidden = true;

            // ---- symbols and timeframes selectors ----
            const symbolsText = el('span');
            const symbolsBtn = el('button', { type: 'button', className: 'zb-pick zb-market-pick', ariaLabel: 'Symbols' });
            symbolsBtn.append(symbolsText, iconEl('chevron-down'));
            const tfsText = el('span');
            const tfsBtn = el('button', { type: 'button', className: 'zb-drop zb-tf-pick', ariaLabel: 'Timeframes' });
            tfsBtn.append(tfsText, iconEl('chevron-down'));
            const marketRow = el('div', 'zb-line', symbolsBtn, tfsBtn);

            // ---- several inputs ----
            const sweepSwitch = createSwitch({
                size: 'sm',
                label: 'Test several inputs',
                onCheckedChange: (on) => {
                    const cfg = sweepCfg();
                    if (!cfg) return;
                    cfg.on = on;
                    save();
                    renderSweep(true);
                    renderAction();
                    syncStatus();
                },
            });
            const sweepRows = el('div', 'zb-sweep-rows');
            const sweepNote = el('div', 'zb-sweep-note');
            const sweepBox = el('div', 'zb-sweep', el('div', 'zb-sweep-head', el('span', '', 'Test several inputs'), sweepSwitch.el), sweepRows, sweepNote);

            // ---- per-symbol summary (multi-symbol runs) ----
            const symRankText = el('span');
            const symRankBtn = el('button', { type: 'button', className: 'zb-drop zb-small', ariaLabel: 'Rank symbols by' });
            symRankBtn.append(symRankText, iconEl('chevron-down'));
            const symRankMenu = new DropdownMenu({
                trigger: symRankBtn,
                host: ctx.host,
                items: [],
                minWidth: '150px',
                onSelect: (v) => {
                    settings.rankBy = v as RankBy;
                    save();
                    rank();
                },
            });
            const symbolsList = el('div', 'zb-runs-list');
            const symbolsBox = el('div', '', card('zb-symbols', el('h3', 'zj-label', el('span', '', 'Best by symbol'), symRankBtn), symbolsList));
            symbolsBox.hidden = true;

            // ---- the runs of the selected symbol ----
            const rankText = el('span');
            const rankBtn = el('button', { type: 'button', className: 'zb-drop zb-small', ariaLabel: 'Rank runs by' });
            rankBtn.append(rankText, iconEl('chevron-down'));
            const rankMenu = new DropdownMenu({
                trigger: rankBtn,
                host: ctx.host,
                items: [],
                minWidth: '150px',
                onSelect: (v) => {
                    settings.rankBy = v as RankBy;
                    save();
                    rank();
                },
            });
            const runsTitle = el('span');
            const best = el('div', 'zb-best');
            const runsList = el('div', 'zb-runs-list');
            runsList.hidden = true;
            const moreBtn = createButton({
                text: '',
                variant: 'ghost',
                size: 'sm',
                onClick: () => {
                    runsList.hidden = !runsList.hidden;
                    renderRuns();
                },
            });
            const runsBox = el('div', '', card('zb-runs', el('h3', 'zj-label', runsTitle, rankBtn), best, moreBtn.el, runsList));
            runsBox.hidden = true;
            const fromBtn = el('button', { type: 'button', className: 'zb-date', ariaLabel: 'From' });
            const toBtn = el('button', { type: 'button', className: 'zb-date', ariaLabel: 'To' });
            const dates = el('div', 'zb-dates', fromBtn, '–', toBtn);
            const status = el('div', 'zb-status');

            // ---- overview ----
            const heroLabel = label('Net P&L');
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
                symbolsBox,
                runsBox,
                card('', el('div', 'zb-hero-top', el('div', '', heroLabel, big, sub, subTrades), curveToggle.el), el('div', 'zb-curve', curve.el)),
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
            const head = el('div', 'zb-head', el('div', 'zb-line', pick, rangeBtn, propsBtn.el, runBtn.el, stopBtn.el), marketRow, dates, sweepBox, status);
            body.append(el('div', 'zj zb', head, tabs.el, overview, tradesPage, reportPage, empty));

            const showPage = () => {
                const has = last !== null || symbolGroups.length > 0;
                empty.hidden = has;
                tabs.el.hidden = !has;
                for (const [value, page] of Object.entries(pages)) page.hidden = !has || value !== settings.tab;
            };
            const setStatus = (text: string, kind: 'info' | 'busy' | 'warn' | 'error' = 'info') => {
                status.textContent = text;
                status.dataset.kind = kind;
            };
            const setEmpty = (title: string, text: string) => {
                empty.replaceChildren(el('b', '', title), text);
            };
            const strategies = () => scriptStore.list().filter((s) => isStrategy(s.source));
            const current = () => (settings.strategy ? scriptStore.get(settings.strategy) : undefined);

            const targetSymbols = (): string[] => (settings.symbols.length ? settings.symbols : chart?.market.symbol ? [chart.market.symbol] : []);
            const targetTimeframes = (): string[] => (settings.timeframes.length ? settings.timeframes : chart?.market.timeframe ? [chart.market.timeframe] : []);
            const totalRunCount = (): number => targetSymbols().length * targetTimeframes().length * sweepCount(sweptAxes());

            const currentConfigKey = (): string => {
                const script = current();
                if (!script || !chart) return '';
                const handle = scriptOnChart(ctx as WidgetContext, script.id);
                const inputs = handle?.inputValues() ?? {};
                const propValues = handle?.propValues() ?? {};
                return JSON.stringify([
                    script.id,
                    script.source,
                    inputs,
                    propValues,
                    targetSymbols(),
                    targetTimeframes(),
                    settings.preset,
                    settings.preset === 'custom' ? (settings.from ?? '') : '',
                    settings.preset === 'custom' ? (settings.to ?? '') : '',
                    sweepCfg(),
                ]);
            };

            const renderAction = () => {
                runBtn.el.hidden = busy;
                stopBtn.el.hidden = !busy;
                runBtn.setDisabled(!current() || !chart || !targetSymbols().length || !targetTimeframes().length);
            };

            const syncStatus = () => {
                if (busy) return;
                const list = strategies();
                const s = current();
                if (!s || !chart) {
                    if (!last) {
                        setEmpty(
                            'Backtest a strategy',
                            list.length
                                ? 'Pick a strategy, markets and a range, then click Run.'
                                : 'Write a strategy in the Script panel with New strategy, then pick it here.',
                        );
                        showPage();
                    }
                    setStatus(list.length ? 'Pick a strategy to test.' : 'No strategies yet.');
                    return;
                }
                const total = totalRunCount();
                if (!last && !symbolGroups.length) {
                    setEmpty('Backtest a strategy', 'Pick a strategy, markets and a range, then click Run.');
                    showPage();
                    if (total > WARN_RUNS) {
                        setStatus(`${count(total, 'run')} — large sweep, click Run to start or Stop anytime.`, 'warn');
                    } else {
                        setStatus(total > 1 ? `Ready — ${count(total, 'run')}, click Run to backtest.` : 'Ready — click Run to backtest.');
                    }
                    return;
                }
                const key = currentConfigKey();
                if (testedKey && key !== testedKey) {
                    if (total > WARN_RUNS) {
                        setStatus(`${count(total, 'run')} — large sweep, click Run to update (Stop anytime).`, 'warn');
                    } else {
                        setStatus('Settings changed — click Run to update.');
                    }
                } else if (testedStatus.text) {
                    setStatus(testedStatus.text, testedStatus.kind);
                }
            };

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
                const preset = PRESETS.find((p) => p.value === settings.preset) ?? PRESETS[1];
                rangeText.textContent = preset.label;
                rangeMenu.setItems(PRESETS.map((p) => ({ id: p.value, label: p.name, checked: p.value === settings.preset })));
                dates.hidden = settings.preset !== 'custom';
                fromBtn.textContent = shortDate(r.from);
                toBtn.textContent = shortDate(r.to);
            };
            /** Currently open trigger-toggled popover (date picker, symbols, or timeframes). */
            let openPop: Popover | null = null;
            const togglePopover = (trigger: HTMLElement, className: string, content: (box: HTMLElement, pop: Popover) => void) => {
                if (openPop?.open && openPop.trigger === trigger) {
                    openPop.hide();
                    return;
                }
                openPop?.hide();
                let pop!: Popover;
                pop = new Popover({
                    trigger,
                    host: ctx.host,
                    className,
                    sideOffset: 4,
                    onClose: () => {
                        trigger.setAttribute('aria-expanded', 'false');
                        if (openPop === pop) openPop = null;
                    },
                    content: (box) => content(box, pop),
                });
                openPop = pop;
                trigger.setAttribute('aria-expanded', 'true');
                pop.show();
            };

            const pickDate = (anchor: HTMLElement, key: 'from' | 'to') => {
                togglePopover(anchor, 'zb-cal', (box, pop) => {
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
                            syncStatus();
                        },
                    });
                    box.append(picker.el);
                });
            };
            fromBtn.addEventListener('click', () => pickDate(fromBtn, 'from'));
            toBtn.addEventListener('click', () => pickDate(toBtn, 'to'));

            const renderMarket = () => {
                const syms = targetSymbols();
                const tfs = targetTimeframes();
                const chartSym = chart?.market.symbol ? displaySymbol(chart.market.symbol) : '';
                const chartTf = chart?.market.timeframe ? tfLabel(chart.market.timeframe) : '';

                // Header badge
                if (!syms.length || !tfs.length) market.textContent = '';
                else if (syms.length === 1 && tfs.length === 1) market.textContent = `${displaySymbol(syms[0]!)} · ${tfLabel(tfs[0]!)}`;
                else if (syms.length === 1) market.textContent = `${displaySymbol(syms[0]!)} · ${count(tfs.length, 'TF')}`;
                else if (tfs.length === 1) market.textContent = `${count(syms.length, 'symbol')} · ${tfLabel(tfs[0]!)}`;
                else market.textContent = `${count(syms.length, 'symbol')} · ${count(tfs.length, 'TF')}`;

                // Symbols button
                if (!settings.symbols.length) {
                    symbolsText.textContent = chartSym ? `Chart (${chartSym})` : 'Chart symbol';
                    symbolsBtn.title = chartSym ? `Using active chart symbol (${chartSym})` : 'Pick symbols to backtest';
                } else if (settings.symbols.length <= 2) {
                    const text = settings.symbols.map(displaySymbol).join(', ');
                    symbolsText.textContent = text;
                    symbolsBtn.title = text;
                } else {
                    symbolsText.textContent = `${settings.symbols.length} symbols`;
                    symbolsBtn.title = settings.symbols.map(displaySymbol).join(', ');
                }

                // Timeframes button
                if (!settings.timeframes.length) {
                    tfsText.textContent = chartTf ? `Chart (${chartTf})` : 'Chart TF';
                    tfsBtn.title = chartTf ? `Using active chart timeframe (${chartTf})` : 'Pick timeframes to backtest';
                } else if (settings.timeframes.length <= 2) {
                    const text = settings.timeframes.map(tfLabel).join(', ');
                    tfsText.textContent = text;
                    tfsBtn.title = text;
                } else {
                    tfsText.textContent = `${settings.timeframes.length} TFs`;
                    tfsBtn.title = settings.timeframes.map(tfLabel).join(', ');
                }
                renderPicker();
                renderSweepNote();
            };

            const openSymbolsPicker = () => {
                togglePopover(symbolsBtn, 'zb-pop', (box) => {
                    const search = el('input', { type: 'search', className: 'zb-pop-search', placeholder: 'Search symbols…', ariaLabel: 'Search symbols' });
                    const reset = el('button', { type: 'button', className: 'zb-pop-reset', textContent: 'Use chart' });
                    const tags = el('div', 'zb-pop-tags');
                    const listEl = el('div', 'zb-pop-list');
                    box.append(el('div', 'zb-pop-top', search, reset), tags, listEl);

                    const hasSymbol = (sym: string) => settings.symbols.some((s) => displaySymbol(s).toUpperCase() === displaySymbol(sym).toUpperCase());
                    const toggleSymbol = (sym: string) => {
                        const norm = displaySymbol(sym).toUpperCase();
                        if (hasSymbol(sym)) {
                            settings.symbols = settings.symbols.filter((s) => displaySymbol(s).toUpperCase() !== norm);
                        } else {
                            settings.symbols = [...settings.symbols, sym];
                        }
                        save();
                        renderMarket();
                        syncStatus();
                        draw();
                    };

                    reset.addEventListener('click', () => {
                        settings.symbols = [];
                        save();
                        renderMarket();
                        syncStatus();
                        draw();
                    });

                    const allCandidates = (): Array<{ ticker: string; description?: string }> => {
                        const seen = new Set<string>();
                        const out: Array<{ ticker: string; description?: string }> = [];
                        const add = (ticker: string, description?: string) => {
                            const key = displaySymbol(ticker).toUpperCase();
                            if (!key || seen.has(key)) return;
                            seen.add(key);
                            out.push({ ticker: displaySymbol(ticker), description });
                        };
                        for (const s of settings.symbols) add(s);
                        if (chart?.market.symbol) add(chart.market.symbol, 'Current chart');
                        for (const d of chart?.data.symbols() ?? []) add(d.ticker, d.description);
                        return out;
                    };

                    const draw = () => {
                        tags.hidden = settings.symbols.length === 0;
                        tags.replaceChildren(
                            ...settings.symbols.map((sym) => {
                                const tag = el('button', { type: 'button', className: 'zb-pop-tag' }, displaySymbol(sym), ' ×');
                                tag.addEventListener('click', () => toggleSymbol(sym));
                                return tag;
                            }),
                        );
                        const q = search.value.trim().toLowerCase();
                        const candidates = allCandidates();
                        const matches = q
                            ? candidates.filter((c) => c.ticker.toLowerCase().includes(q) || (c.description?.toLowerCase().includes(q) ?? false))
                            : candidates;
                        const shown = matches.slice(0, 80);
                        if (!shown.length) {
                            listEl.replaceChildren(el('div', 'zb-pop-empty', q ? `Press Enter to add “${search.value.trim().toUpperCase()}”.` : 'No symbols loaded yet.'));
                            return;
                        }
                        listEl.replaceChildren(
                            ...shown.map((c) => {
                                const selected = hasSymbol(c.ticker);
                                const rowEl = el(
                                    'button',
                                    { type: 'button', className: 'zb-pop-item' },
                                    el('span', 'zb-pop-check', selected ? '✓' : ''),
                                    el('span', 'zb-pop-sym', c.ticker),
                                    el('span', 'zb-pop-desc', c.description ?? ''),
                                );
                                rowEl.setAttribute('aria-selected', String(selected));
                                rowEl.addEventListener('click', () => toggleSymbol(c.ticker));
                                return rowEl;
                            }),
                        );
                    };

                    search.addEventListener('input', draw);
                    search.addEventListener('keydown', (e) => {
                        if (e.key !== 'Enter') return;
                        e.preventDefault();
                        const q = search.value.trim();
                        if (!q) return;
                        const first = allCandidates().find((c) => c.ticker.toLowerCase().includes(q.toLowerCase()));
                        toggleSymbol(first ? first.ticker : q.toUpperCase());
                        search.value = '';
                        draw();
                    });

                    draw();
                    void chart?.data.ready().then(() => {
                        if (box.isConnected) draw();
                    });
                    setTimeout(() => search.focus(), 0);
                });
            };

            const openTimeframesPicker = () => {
                togglePopover(tfsBtn, 'zb-pop zb-tf-pop', (box) => {
                    const reset = el('button', { type: 'button', className: 'zb-pop-reset', textContent: 'Use chart' });
                    const grid = el('div', 'zb-tf-grid');
                    box.append(el('div', 'zb-pop-top', el('span', 'zb-pop-title', 'Timeframes'), reset), grid);

                    const tfOrder = (tf: string) => timeframeToMs(tf) || Number.MAX_SAFE_INTEGER;
                    const allTfs = (): string[] => {
                        const set = new Set<string>(TIMEFRAME_CHOICES);
                        if (chart?.market.timeframe) set.add(chart.market.timeframe);
                        for (const t of settings.timeframes) set.add(t);
                        return [...set].sort((a, b) => tfOrder(a) - tfOrder(b));
                    };

                    const draw = () => {
                        grid.replaceChildren(
                            ...allTfs().map((tf) => {
                                const on = settings.timeframes.includes(tf);
                                const btn = el('button', { type: 'button', className: 'zb-chip', textContent: tfLabel(tf) });
                                btn.setAttribute('aria-pressed', String(on));
                                btn.addEventListener('click', () => {
                                    settings.timeframes = on
                                        ? settings.timeframes.filter((x) => x !== tf)
                                        : [...settings.timeframes, tf].sort((a, b) => tfOrder(a) - tfOrder(b));
                                    save();
                                    renderMarket();
                                    syncStatus();
                                    draw();
                                });
                                return btn;
                            }),
                        );
                    };

                    reset.addEventListener('click', () => {
                        settings.timeframes = [];
                        save();
                        renderMarket();
                        syncStatus();
                        draw();
                    });
                    draw();
                });
            };

            symbolsBtn.addEventListener('click', openSymbolsPicker);
            tfsBtn.addEventListener('click', openTimeframesPicker);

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
                renderAction();
            };
            const choose = (id: string) => {
                if (!scriptStore.get(id) || id === settings.strategy) return;
                settings.strategy = id;
                save();
                renderPicker();
                renderSweep(true);
                syncStatus();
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

            const titleOf = (key: string): string => schema.inputs.find((i) => i.key === key)?.title || key;
            const sweepCfg = (): SweepConfig | undefined => {
                const id = settings.strategy;
                if (!id) return undefined;
                const cfg = (settings.sweep[id] ??= { on: false, ranges: {}, choices: {} });
                cfg.choices ??= {};
                return cfg;
            };

            /** The active sweep axes (O(1) descriptors — never materialises all combinations up front). */
            const sweptAxes = (): SweepAxis[] => {
                const cfg = sweepCfg();
                if (!cfg?.on) return [];
                const axes: SweepAxis[] = [];
                for (const i of schema.inputs.filter(sweepable)) {
                    if (isNumericSweepable(i)) {
                        const r = cfg.ranges[i.key];
                        if (!r) continue;
                        const axis: SweepAxis = { kind: 'range', key: i.key, from: r.from, to: r.to, step: r.step, type: i.type === 'int' ? 'int' : 'float' };
                        if (axisLength(axis) > 0) axes.push(axis);
                    } else {
                        const allowed = choiceOptions(i);
                        const picked = [...new Set((cfg.choices?.[i.key] ?? []).filter((v) => allowed.includes(v)))];
                        if (picked.length > 0) axes.push({ kind: 'choices', key: i.key, values: picked });
                    }
                }
                return axes;
            };

            /** Read the picked strategy's inputs from its code, for the sweep controls. Skips while a test is running. */
            const loadSchema = () => {
                if (busy) return;
                const s = current();
                if (!s || s.source === schema.source) return;
                const source = s.source;
                runner
                    .schema(source)
                    .then((inputs) => {
                        if (current()?.source !== source) return;
                        schema = { source, inputs };
                        renderSweep(true);
                        renderAction();
                        syncStatus();
                    })
                    .catch(() => undefined);
            };

            const renderSweep = (forceRebuild = false) => {
                const cfg = sweepCfg();
                loadSchema();
                sweepBox.hidden = !cfg;
                if (!cfg) {
                    sweepRenderedKey = '';
                    return;
                }
                sweepSwitch.setChecked(cfg.on);
                sweepRows.hidden = !cfg.on;
                sweepNote.hidden = !cfg.on;
                if (!cfg.on) return;
                const items = schema.inputs.filter(sweepable);
                const handle = chart && settings.strategy ? scriptOnChart(ctx as WidgetContext, settings.strategy) : undefined;
                const now = handle?.inputValues() ?? {};
                const nextRenderKey = `${settings.strategy ?? ''}|${items.map((i) => `${i.key}:${i.type}:${i.title ?? ''}:${(i.options ?? []).join(',')}`).join('|')}`;
                if (!forceRebuild && sweepRenderedKey === nextRenderKey) {
                    // Refresh numeric placeholders only, so active input focus and edits are never disturbed.
                    for (const i of items) {
                        if (!isNumericSweepable(i)) continue;
                        const fixed = String(now[i.key] ?? i.defval ?? '');
                        for (const inputEl of sweepRows.querySelectorAll<HTMLInputElement>(`input[data-key="${CSS.escape(i.key)}"]`)) {
                            if (inputEl.dataset.end !== 'step') inputEl.placeholder = fixed;
                        }
                    }
                    renderSweepNote();
                    return;
                }
                sweepRenderedKey = nextRenderKey;
                const readRow = (key: string) => {
                    const values = [...sweepRows.querySelectorAll<HTMLInputElement>(`input[data-key="${CSS.escape(key)}"]`)].map((x) => Number(x.value === '' ? Number.NaN : x.value));
                    const [from, to, step] = values as [number, number, number];
                    if ([from, to, step].every(Number.isFinite) && step > 0) cfg.ranges[key] = { from, to, step };
                    else delete cfg.ranges[key];
                };
                const cell = (key: string, end: keyof SweepRange, fixed: InputValue | undefined): HTMLInputElement => {
                    const r = cfg.ranges[key];
                    const box = el('input', { type: 'number', className: 'zb-num', step: 'any', value: r ? String(r[end]) : '', placeholder: end === 'step' ? '' : String(fixed ?? '') });
                    box.setAttribute('aria-label', `${titleOf(key)} ${end}`);
                    box.dataset.key = key;
                    box.dataset.end = end;
                    box.addEventListener('input', () => {
                        readRow(key);
                        renderSweepNote();
                        renderAction();
                        syncStatus();
                    });
                    box.addEventListener('change', () => {
                        readRow(key);
                        save();
                        renderSweepNote();
                        renderAction();
                        syncStatus();
                    });
                    return box;
                };
                const choiceRow = (i: InputSchema): HTMLElement => {
                    const opts = choiceOptions(i);
                    const chips = el(
                        'div',
                        'zb-chips',
                        ...opts.map((opt) => {
                            const selected = () => (cfg.choices?.[i.key] ?? []).includes(opt);
                            const chip = el('button', { type: 'button', className: 'zb-chip', textContent: valueText(opt) });
                            chip.setAttribute('aria-pressed', String(selected()));
                            chip.addEventListener('click', () => {
                                const prev = cfg.choices?.[i.key] ?? [];
                                const next = prev.includes(opt) ? prev.filter((x) => x !== opt) : [...prev, opt];
                                cfg.choices ??= {};
                                if (next.length) cfg.choices[i.key] = next;
                                else delete cfg.choices[i.key];
                                chip.setAttribute('aria-pressed', String(next.includes(opt)));
                                save();
                                renderSweepNote();
                                renderAction();
                                syncStatus();
                            });
                            return chip;
                        }),
                    );
                    return chips;
                };

                const hasNumeric = items.some(isNumericSweepable);
                const headerRow = !items.length
                    ? []
                    : hasNumeric
                      ? [el('span', 'zb-col', 'Input'), el('span', 'zb-col', 'From'), el('span', 'zb-col', 'To'), el('span', 'zb-col', 'Step')]
                      : [el('span', 'zb-col', 'Input'), el('span', 'zb-col zb-col-wide', 'Values')];

                sweepRows.replaceChildren(
                    ...headerRow,
                    ...items.flatMap((i) => {
                        const fixed = now[i.key] ?? i.defval;
                        const name = el('span', '', i.title || i.key);
                        name.title = i.title || i.key;
                        if (isChoiceSweepable(i)) return [name, choiceRow(i)];
                        return [name, cell(i.key, 'from', fixed), cell(i.key, 'to', fixed), cell(i.key, 'step', fixed)];
                    }),
                );
                renderSweepNote();
            };

            const renderSweepNote = () => {
                const items = schema.inputs.filter(sweepable);
                const axes = sweptAxes();
                const comboCount = sweepCount(axes);
                const markets = Math.max(1, targetSymbols().length) * Math.max(1, targetTimeframes().length);
                const total = comboCount * markets;
                const large = total > WARN_RUNS;
                sweepNote.dataset.kind = large ? 'warn' : 'info';
                sweepNote.textContent = !items.length
                    ? schema.source
                        ? 'This strategy has no inputs to vary.'
                        : 'Reading the strategy’s inputs…'
                    : !axes.length
                      ? 'Set from/to/step for numbers or pick choices. Unset inputs keep their value.'
                      : large
                        ? `${markets > 1 ? `${count(comboCount, 'combination')} × ${count(markets, 'market')} = ` : ''}${count(total, 'run')} — large sweep (top ${TOP_K_PER_METRIC} kept per metric; Stop anytime).`
                        : markets > 1
                          ? `${count(comboCount, 'combination')} × ${count(markets, 'market')} = ${count(total, 'run')} — click Run to test.`
                          : `${count(comboCount, 'run')} — click Run to test.`;
            };

            const activeGroup = (): SymbolGroup | undefined => symbolGroups.find((g) => g.symbol === shownSymbol) ?? symbolGroups[0];
            const activeRuns = (): MarketRun[] => activeGroup()?.runs ?? [];
            const showTfCol = (): boolean => (testContext?.timeframes.length ?? 0) > 1;
            const inputText = (r: MarketRun): string => {
                const parts = [...(showTfCol() ? [tfLabel(r.timeframe)] : []), ...sweptKeys.map((k) => `${titleOf(k)} ${valueText(r.inputs[k]!)}`)];
                return parts.join(' · ');
            };

            const rememberBars = (key: string, list: OHLCV[]) => {
                barsCache.delete(key);
                barsCache.set(key, { at: Date.now(), list });
                while (barsCache.size > MAX_BARS_CACHE) {
                    const oldest = barsCache.keys().next().value;
                    if (oldest === undefined) break;
                    barsCache.delete(oldest);
                }
            };

            const rememberDetail = (cacheKey: string, detail: BacktestRunDetail) => {
                detailCache.delete(cacheKey);
                detailCache.set(cacheKey, detail);
                while (detailCache.size > MAX_DETAIL_CACHE) {
                    const oldest = detailCache.keys().next().value;
                    if (oldest === undefined) break;
                    detailCache.delete(oldest);
                }
            };

            const applyDetail = (r: MarketRun, detail: BacktestRunDetail, props: StrategyProps) => {
                last = { ...detail, props, symbol: r.symbol, timeframe: r.timeframe };
                renderReport(r);
                renderSymbols();
                renderRuns();
            };

            /** Order every symbol's runs and the per-symbol summary by `settings.rankBy`, then show the winner. */
            const rank = () => {
                for (const g of symbolGroups) {
                    g.runs = rankRuns(g.runs, (r) => r.figures, settings.rankBy);
                }
                const withRuns = symbolGroups.filter((g) => g.runs.length > 0);
                const failed = symbolGroups.filter((g) => g.runs.length === 0);
                symbolGroups = [...rankRuns(withRuns, (g) => g.runs[0]!.figures, settings.rankBy), ...failed];
                if (!symbolGroups.some((g) => g.symbol === shownSymbol)) shownSymbol = symbolGroups[0]?.symbol ?? '';
                const g = activeGroup();
                if (g?.runs.length) showRun(0);
                else {
                    renderSymbols();
                    renderRuns();
                    showPage();
                }
            };

            const loadBarsFor = async (symbol: string, tf: string, from: number, to: number): Promise<OHLCV[]> => {
                const target = chart;
                if (!target) throw new Error('No chart is active.');
                const resolved = target.data.resolve(symbol);
                const provider = resolved && target.data.providerInstance(resolved.provider);
                if (!resolved || !provider) throw new Error(`No data provider serves ${displaySymbol(symbol)}.`);
                const step = timeframeToMs(tf) || 60_000;
                const key = `${symbol}|${tf}|${isoDay(from)}|${isoDay(to)}`;
                const cached = barsCache.get(key);
                if (cached && Date.now() - cached.at <= BARS_FRESH_MS) return cached.list;
                const list = (await provider.getBars(resolved.ticker, tf, { from: from - WARM_UP_BARS * step, to })).filter((b) => b.time <= to);
                rememberBars(key, list);
                return list;
            };

            const showRun = (i: number) => {
                const groupRuns = activeRuns();
                const r = groupRuns[i];
                const tc = testContext;
                if (!r || !tc) return;
                shownRun = i;
                const cached = bestDetails.get(r.cacheKey) ?? detailCache.get(r.cacheKey);
                if (cached) {
                    applyDetail(r, cached, tc.props);
                    return;
                }
                renderSymbols();
                renderRuns();
                if (busy) return;
                const reqId = (detailId += 1);
                setStatus(`Loading ${displaySymbol(r.symbol)} ${tfLabel(r.timeframe)} (run ${i + 1} of ${groupRuns.length})…`, 'busy');
                void loadBarsFor(r.symbol, r.timeframe, r.from, r.to)
                    .then((loaded) => {
                        if (reqId !== detailId || testContext !== tc) return;
                        return runner.detail({
                            source: tc.source,
                            barsKey: r.barsKey,
                            bars: loaded,
                            inputs: r.inputs,
                            spec: r.spec,
                            propValues: tc.propValues,
                            start: r.from,
                            symbol: displaySymbol(r.symbol),
                            curvePoints: CURVE_POINTS,
                        });
                    })
                    .then((detail) => {
                        if (!detail || reqId !== detailId || testContext !== tc) return;
                        rememberDetail(r.cacheKey, detail);
                        applyDetail(r, detail, tc.props);
                        syncStatus();
                    })
                    .catch((err) => {
                        if (reqId !== detailId || err instanceof BacktestCancelledError) return;
                        setStatus(err instanceof Error ? err.message : String(err), 'error');
                    });
            };

            const selectSymbol = (symbol: string) => {
                if (shownSymbol === symbol) return;
                shownSymbol = symbol;
                runsList.hidden = true;
                const g = activeGroup();
                if (g?.runs.length) showRun(0);
                else {
                    renderSymbols();
                    renderRuns();
                }
            };

            const renderSymbols = () => {
                const multi = symbolGroups.length > 1;
                symbolsBox.hidden = !multi;
                if (!multi) return;
                const by = RANKINGS.find((r) => r.value === settings.rankBy) ?? RANKINGS[0]!;
                symRankText.textContent = by.label;
                symRankMenu.setItems(RANKINGS.map((r) => ({ id: r.value, label: r.label, checked: r.value === settings.rankBy })));
                const head = el('tr', '', el('th', '', 'Symbol'), el('th', '', 'Net'), el('th', '', 'PF'), el('th', '', 'Win'), el('th', '', 'Max DD'), el('th', '', 'Trades'));
                const rows = symbolGroups.map((g) => {
                    const top = g.runs[0];
                    if (!top) {
                        const tr = el(
                            'tr',
                            '',
                            el('td', '', el('div', 'zb-sym-cell', el('span', 'zb-sym-name', displaySymbol(g.symbol)))),
                            el('td', { className: 'zb-sym-err', colSpan: 5 }, g.error ?? 'No runs'),
                        );
                        return tr;
                    }
                    const f = top.figures;
                    const subInputs = sweptKeys.map((k) => `${titleOf(k)} ${valueText(top.inputs[k]!)}`).join(' · ');
                    const nameCell = el(
                        'div',
                        'zb-sym-cell',
                        el('span', 'zb-sym-name', displaySymbol(g.symbol), el('span', 'zb-sym-tf', tfLabel(top.timeframe))),
                        ...(subInputs ? [el('span', { className: 'zb-sym-sub', title: subInputs }, subInputs)] : []),
                    );
                    const tr = el(
                        'tr',
                        '',
                        el('td', '', nameCell),
                        el('td', toneClass(f.net), signed(f.net)),
                        el('td', '', ratio(f.profitFactor)),
                        el('td', '', pct(f.winRate)),
                        el('td', '', f.maxDrawdown ? `−${money(f.maxDrawdown)}` : money(0)),
                        el('td', '', String(f.trades)),
                    );
                    if (g.symbol === shownSymbol) tr.dataset.selected = '';
                    tr.addEventListener('click', () => selectSymbol(g.symbol));
                    return tr;
                });
                symbolsList.replaceChildren(el('table', '', el('thead', '', head), el('tbody', '', ...rows)));
            };

            const renderRuns = () => {
                const group = activeGroup();
                const groupRuns = group?.runs ?? [];
                const totalTested = group?.totalTested ?? groupRuns.length;
                const many = totalTested > 1 || groupRuns.length > 1;
                runsBox.hidden = !many;
                if (!many) return;
                const multiSym = symbolGroups.length > 1;
                rankBtn.hidden = multiSym;
                const by = RANKINGS.find((r) => r.value === settings.rankBy) ?? RANKINGS[0]!;
                rankText.textContent = by.label;
                rankMenu.setItems(RANKINGS.map((r) => ({ id: r.value, label: r.label, checked: r.value === settings.rankBy })));
                const prefix = multiSym ? `${displaySymbol(shownSymbol)} · ` : '';
                runsTitle.textContent = shownRun === 0
                    ? `${prefix}Best of ${totalTested.toLocaleString('en-US')} runs${multiSym ? '' : ' by'}`
                    : `${prefix}Run ${shownRun + 1} of ${totalTested.toLocaleString('en-US')}${multiSym ? '' : ' by'}`;
                const shown = groupRuns[shownRun]!;
                const pills = [
                    ...(showTfCol() ? [el('span', '', tfLabel(shown.timeframe))] : []),
                    ...sweptKeys.map((k) => el('span', '', `${titleOf(k)} ${valueText(shown.inputs[k]!)}`)),
                ];
                best.replaceChildren(...pills);
                const visibleRuns = groupRuns.slice(0, MAX_DISPLAY_RUNS);
                const truncated = visibleRuns.length < totalTested;
                moreBtn.setText(
                    runsList.hidden
                        ? truncated
                            ? `Show top ${visibleRuns.length.toLocaleString('en-US')} runs`
                            : `Show ${count(visibleRuns.length - 1, 'more run')}`
                        : 'Show less',
                );
                if (runsList.hidden) return;
                const head = el(
                    'tr',
                    '',
                    el('th', '', '#'),
                    ...(showTfCol() ? [el('th', '', 'TF')] : []),
                    ...sweptKeys.map((k) => el('th', '', titleOf(k))),
                    el('th', '', 'Net'),
                    el('th', '', 'PF'),
                    el('th', '', 'Win'),
                    el('th', '', 'Max DD'),
                    el('th', '', 'Trades'),
                );
                const rows = visibleRuns.map((r, i) => {
                    const f = r.figures;
                    const net = el('td', toneClass(f.net), signed(f.net));
                    const tr = el(
                        'tr',
                        '',
                        el('td', '', String(i + 1)),
                        ...(showTfCol() ? [el('td', '', tfLabel(r.timeframe))] : []),
                        ...sweptKeys.map((k) => el('td', '', valueText(r.inputs[k]!))),
                        net,
                        el('td', '', ratio(f.profitFactor)),
                        el('td', '', pct(f.winRate)),
                        el('td', '', f.maxDrawdown ? `−${money(f.maxDrawdown)}` : money(0)),
                        el('td', '', String(f.trades)),
                    );
                    tr.title = inputText(r);
                    if (i === shownRun) tr.dataset.selected = '';
                    tr.addEventListener('click', () => showRun(i));
                    return tr;
                });
                runsList.replaceChildren(el('table', '', el('thead', '', head), el('tbody', '', ...rows)));
            };

            const renderCurve = () => {
                if (last) curve.setData(curveMode === 'equity' ? last.report.equity : last.report.drawdown);
            };

            const renderReport = (activeRun: MarketRun) => {
                if (!last) return;
                const { report: r, props: p } = last;
                const s = r.stats;
                heroLabel.textContent = symbolGroups.length > 1 || showTfCol()
                    ? `Net P&L · ${displaySymbol(activeRun.symbol)} ${tfLabel(activeRun.timeframe)}`
                    : 'Net P&L';
                big.textContent = signed(s.net);
                big.className = `zb-big ${toneClass(s.net)}`.trim();
                sub.textContent = `${r.netPct >= 0 ? '+' : '−'}${(Math.abs(r.netPct) * 100).toFixed(2)}% of ${money(p.capital)} · ${shortDate(activeRun.first)} – ${shortDate(activeRun.to)}`;
                subTrades.textContent = `${count(s.trades, 'trade')} (${s.wins}W / ${s.losses}L)${s.expectancy === null ? '' : ` · ${signed(s.expectancy)} a trade`}`;
                renderCurve();
                tiles.replaceChildren(
                    tile('Win rate', pct(s.winRate), `${s.wins} of ${count(s.trades, 'trade')}`),
                    tile('Profit factor', ratio(s.profitFactor), `${money(r.grossProfit)} won · ${money(r.grossLoss)} lost`),
                    tile('Max drawdown', r.maxDrawdown ? `−${money(r.maxDrawdown)}` : money(0), `${(r.maxDrawdownPct * 100).toFixed(2)}% from the high`, r.maxDrawdown > 0 ? 'zj-loss' : ''),
                    tile('Commission', money(last.costs), p.commission ? `${s.trades ? money(last.costs / s.trades) : money(0)} a trade` : 'None set in Properties'),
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
                assumedRows.replaceChildren(
                    row('Market', `${displaySymbol(activeRun.symbol)} · ${tfLabel(activeRun.timeframe)}`),
                    ...sweptKeys.map((k) => row(titleOf(k), valueText(activeRun.inputs[k]!))),
                    ...assumptions(p).map(([name, value]) => row(name, value)),
                );
                meta.clear();
                const comments = new Map(last.exitReasons);
                [...r.trades].sort((a, b) => a.openedAt - b.openedAt).forEach((t, i) => meta.set(t.key, { n: i + 1, reason: comments.get(t.key) ?? '' }));
                table.setRows(r.trades);
                tabs.setCount('trades', s.trades || null);
                showPage();
            };

            /** Move the chart to a trade when it belongs to the active chart's symbol. */
            const reveal = (t: JournalTrade) => {
                if (!chart) return;
                const chartSym = displaySymbol(chart.market.symbol ?? '').toUpperCase();
                if (chartSym && displaySymbol(t.symbol).toUpperCase() !== chartSym) return;
                const bar = timeframeToMs(chart.market.timeframe ?? '60') || 60_000;
                const pad = Math.max(30 * bar, (t.closedAt - t.openedAt) / 2);
                chart.setVisibleRange({ from: t.openedAt - pad, to: t.closedAt + pad });
            };

            const stopRun = () => {
                runId += 1;
                detailId += 1;
                runner.cancel();
                busy = false;
                renderAction();
                setStatus('Stopped.');
                loadSchema();
            };

            const run = async () => {
                const target = chart;
                const script = current();
                const id = (runId += 1);
                detailId += 1;
                const fresh = () => id === runId;
                if (!script || !target) {
                    syncStatus();
                    return;
                }
                const syms = targetSymbols();
                const tfs = targetTimeframes();
                if (!syms.length || !tfs.length) {
                    syncStatus();
                    return;
                }

                busy = true;
                renderAction();
                try {
                    if (schema.source !== script.source) {
                        const inputsSchema = await runner.schema(script.source);
                        if (!fresh()) return;
                        schema = { source: script.source, inputs: inputsSchema };
                        renderSweep(true);
                    }
                    const axes = sweptAxes();
                    const comboCount = sweepCount(axes);
                    const totalMarkets = syms.length * tfs.length;
                    const totalRuns = totalMarkets * comboCount;

                    const { from, to } = range();
                    const handle = scriptOnChart(ctx as WidgetContext, script.id);
                    const inputs: Record<string, InputValue> = handle?.inputValues() ?? {};
                    const propValues: Record<string, InputValue> = handle?.propValues() ?? {};
                    const configKey = currentConfigKey();
                    const base = { ...Object.fromEntries(schema.inputs.map((i) => [i.key, i.defval])), ...inputs };

                    const nextGroups: SymbolGroup[] = [];
                    const nextBestDetails = new Map<string, BacktestRunDetail>();
                    let resolvedProps: StrategyProps | null = null;
                    let marketIdx = 0;
                    let completedAcrossMarkets = 0;
                    const startedAt = performance.now();

                    for (const symbol of syms) {
                        const symLabel = displaySymbol(symbol);
                        const groupRuns: MarketRun[] = [];
                        let symTotalTested = 0;
                        const symDetails = new Map<string, BacktestRunDetail>();
                        let symError: string | undefined;
                        let spec: PaperSpec | undefined;

                        for (const tf of tfs) {
                            marketIdx += 1;
                            const tag = totalMarkets > 1 ? `[${marketIdx}/${totalMarkets}] ${symLabel} · ${tfLabel(tf)} — ` : '';
                            try {
                                const barsKey = `${symbol}|${tf}|${isoDay(from)}|${isoDay(to)}`;
                                if (!barsCache.has(barsKey) || Date.now() - barsCache.get(barsKey)!.at > BARS_FRESH_MS) {
                                    setStatus(`${tag}Loading ${symLabel} ${tfLabel(tf)} from ${shortDate(from)}…`, 'busy');
                                }
                                const loaded = await loadBarsFor(symbol, tf, from, to);
                                if (!fresh()) return;
                                const traded = loaded.filter((b) => b.time >= from).length;
                                if (!traded) throw new Error(`No ${symLabel} bars between ${shortDate(from)} and ${shortDate(to)}.`);

                                spec ??= (await specOf?.(symbol).catch(() => undefined)) ?? fallbackSpec(symLabel, loaded);
                                if (!fresh()) return;

                                setStatus(
                                    comboCount > 1
                                        ? `${tag}Testing 1 of ${comboCount.toLocaleString('en-US')} runs…`
                                        : `${tag}Testing ${script.name || 'the strategy'} over ${count(traded, 'bar')}…`,
                                    'busy',
                                );

                                const res = await runner.sweep(
                                    {
                                        source: script.source,
                                        name: script.name,
                                        barsKey,
                                        bars: loaded,
                                        base,
                                        axes,
                                        topK: TOP_K_PER_METRIC,
                                        spec,
                                        propValues,
                                        start: from,
                                        symbol: symLabel,
                                        rankBy: settings.rankBy,
                                        curvePoints: CURVE_POINTS,
                                    },
                                    (doneCount, totalCount, workers) => {
                                        if (!fresh() || totalCount <= 1) return;
                                        const globalDone = completedAcrossMarkets + doneCount;
                                        const elapsed = performance.now() - startedAt;
                                        const eta = elapsed >= 1500 && globalDone > 0 && globalDone < totalRuns
                                            ? ` · ${formatEta((elapsed / globalDone) * (totalRuns - globalDone))}`
                                            : '';
                                        const poolNote = workers > 1 ? ` · ${workers} threads` : '';
                                        const progressText = totalMarkets > 1
                                            ? `${globalDone.toLocaleString('en-US')} / ${totalRuns.toLocaleString('en-US')} runs`
                                            : `run ${doneCount.toLocaleString('en-US')} of ${totalCount.toLocaleString('en-US')}`;
                                        setStatus(`${tag}Testing ${progressText}${poolNote}${eta}…`, 'busy');
                                    },
                                );
                                if (!fresh()) return;

                                completedAcrossMarkets += res.totalTested;
                                symTotalTested += res.totalTested;
                                resolvedProps = res.props;
                                if (schema.source !== script.source || schema.inputs.length !== res.inputsSchema.length) {
                                    schema = { source: script.source, inputs: res.inputsSchema };
                                    renderSweep();
                                }

                                const first = Math.max(from, loaded[0]!.time);
                                for (const r of res.runs) {
                                    const cacheKey = `${symbol}|${tf}|${r.index}`;
                                    groupRuns.push({
                                        ...r,
                                        symbol,
                                        timeframe: tf,
                                        cacheKey,
                                        barsKey,
                                        from,
                                        to,
                                        first,
                                        traded,
                                        spec: spec!,
                                    });
                                }
                                if (res.detail) {
                                    const { index, ...detail } = res.detail;
                                    symDetails.set(`${symbol}|${tf}|${index}`, detail);
                                }
                            } catch (err) {
                                if (!fresh() || err instanceof BacktestCancelledError) return;
                                if (totalMarkets === 1) throw err;
                                symError = err instanceof Error ? err.message : String(err);
                            }
                        }

                        // Retain Top-K across all 4 metrics for this symbol and keep its winner detail for instant switching.
                        if (groupRuns.length) {
                            const pruned = retainTopRuns(groupRuns, (r) => r.figures, TOP_K_PER_METRIC);
                            const rankedSym = rankRuns(pruned, (r) => r.figures, settings.rankBy);
                            const winner = rankedSym[0]!;
                            const winnerDetail = symDetails.get(winner.cacheKey);
                            if (winnerDetail) nextBestDetails.set(winner.cacheKey, winnerDetail);
                            nextGroups.push({ symbol, totalTested: symTotalTested, runs: rankedSym });
                        } else {
                            nextGroups.push({ symbol, totalTested: 0, runs: [], error: symError ?? 'No runs completed.' });
                        }
                    }

                    if (!fresh()) return;
                    if (!resolvedProps) throw new Error(nextGroups[0]?.error ?? 'No backtest runs completed.');

                    bestDetails.clear();
                    for (const [k, v] of nextBestDetails) bestDetails.set(k, v);
                    detailCache.clear();
                    const settingsNote = handle ? '' : ' · default inputs and properties';
                    testContext = { source: script.source, propValues, props: resolvedProps, settingsNote, timeframes: [...tfs] };
                    testedKey = configKey;
                    sweptKeys = axes.map((x) => x.key);
                    symbolGroups = nextGroups;
                    shownSymbol = '';
                    runsList.hidden = true;
                    rank();

                    const active = activeGroup();
                    const top = active?.runs[0];
                    const topDetail = top ? bestDetails.get(top.cacheKey) : undefined;
                    const refused = topDetail?.refused.length ? ` · ${count(topDetail.refused.length, 'order')} refused: ${topDetail.refused[0]!.reason}` : '';
                    const completedRuns = symbolGroups.reduce((sum, g) => sum + g.totalTested, 0);
                    const elapsedSec = ((performance.now() - startedAt) / 1000).toFixed(1);
                    const summaryHead = totalMarkets > 1
                        ? `${count(syms.length, 'symbol')} · ${count(tfs.length, 'TF')} · ${count(completedRuns, 'run')}`
                        : `${count(top?.traded ?? 0, 'bar')}${completedRuns > 1 ? ` · ${count(completedRuns, 'run')}` : ''}`;
                    testedStatus = {
                        text: `${summaryHead} (${elapsedSec}s) · updated ${new Date().toLocaleTimeString('en-GB', { hour: '2-digit', minute: '2-digit' })}${settingsNote}${refused}`,
                        kind: refused ? 'error' : 'info',
                    };
                    setStatus(testedStatus.text, testedStatus.kind);
                } catch (err) {
                    if (fresh() && !(err instanceof BacktestCancelledError)) {
                        setStatus(err instanceof Error ? err.message : String(err), 'error');
                    }
                } finally {
                    if (fresh()) {
                        busy = false;
                        renderAction();
                        loadSchema();
                    }
                }
            };

            const watch = (next: Vela) => {
                const offMarket = next.on('market:changed', () => {
                    renderMarket();
                    syncStatus();
                });
                // Inputs and properties of the strategy on this chart: notify the user without auto-running.
                const offInputs = next.on('indicator:inputs', ({ id }: { id: string }) => {
                    if (settings.strategy && id === scriptIndicatorId(settings.strategy)) {
                        renderSweep();
                        syncStatus();
                    }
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
                renderSweep();
                syncStatus();
            });
            take(scriptStore.takeBacktest());
            renderRange();
            renderMarket();
            renderSweep();
            syncStatus();
            showPage();
            return {
                onChart(next) {
                    chart = next;
                    openPop?.hide();
                    openPop = null;
                    offChart();
                    offChart = watch(next);
                    preferChart();
                    renderMarket();
                    renderSweep();
                    syncStatus();
                },
                onOpen: () => {
                    renderMarket();
                    renderSweep();
                    syncStatus();
                },
                destroy() {
                    runId += 1;
                    detailId += 1;
                    runner.destroy();
                    barsCache.clear();
                    symbolGroups = [];
                    last = null;
                    testContext = null;
                    bestDetails.clear();
                    detailCache.clear();
                    openPop?.hide();
                    openPop = null;
                    offChart();
                    offBacktest();
                    offStore();
                    menu.destroy();
                    curve.destroy();
                    returns.destroy();
                    table.destroy();
                    rangeMenu.destroy();
                    rankMenu.destroy();
                    symRankMenu.destroy();
                    sweepSwitch.destroy();
                    runBtn.destroy();
                    stopBtn.destroy();
                    moreBtn.destroy?.();
                    curveToggle.destroy();
                    tabs.destroy();
                    propsBtn.destroy?.();
                },
            };
        },
    });
}
