import { registerIcon, registerSidePanel, type InputSchema, type InputValue, type OHLCV, type WidgetContext } from '../../src/plugin';
import type { Vela } from '../../src/Vela';
import { injectStyles } from '../../src/ui';
import { timeframeToMs } from '../../src/data/timeframe';
import { createButton } from '@luxalgo/vela-ui/button';
import { DropdownMenu } from '@luxalgo/vela-ui/dropdown-menu';
import { Popover } from '@luxalgo/vela-ui/popover';
import { createSwitch } from '@luxalgo/vela-ui/switch';
import { createTabs } from '@luxalgo/vela-ui/tabs';
import { createToggleGroup } from '@luxalgo/vela-ui/toggle-group';
import { iconEl } from '@luxalgo/vela-ui/icons';
import { el } from '../lib/dom';
import { money } from '../lib/format';
import { readJson, writeJson } from '../lib/storage';
import {
    downloadExport,
    exportBacktestHtml,
    exportBacktestXlsx,
    exportBacktestXml,
    exportFilename,
    type BacktestExportPayload,
} from '../algo/backtest-export';
import type { BacktestReport, TradeDetailRow } from '../algo/backtest-report';
import {
    BacktestCancelledError,
    createBacktestRunner,
    type BacktestRunDetail,
    type SweepRunSummary,
} from '../algo/backtest-runner';
import { runMonteCarlo, type MonteCarloMethod, type MonteCarloResult, type SimulatedPathSummary } from '../algo/monte-carlo';
import { createLiveSimulation, LIVE_CURVE_STEPS, resampleNetCurve, type LiveSimulationAccumulator } from '../algo/live-simulation';
import { strategyPropSchema, type StrategyProps } from '../algo/properties';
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
import {
    bestPerSymbol,
    buildSymbolTimeframeMatrix,
    countActiveFilters,
    defaultSweepFilter,
    filterAndRankSweepRuns,
    type SweepFilterState,
} from '../algo/sweep-filter';
import { fallbackSpec, type SpecLookup } from '../indicators/script/engine';
import type { JournalTrade } from '../journal/model';
import { STYLE as JOURNAL_STYLE, card, pct, price, ratio, signed, toneClass } from '../journal/ui';
import type { PaperSpec } from '../replay/paper';
import { createTradingCalendarCard } from './backtest-calendar';
import {
    createChartTooltip,
    createDurationScatterChart,
    createEquityAreaChart,
    createMcDistChart,
    createMonteCarloPathsChart,
    createPnlHistogramChart,
    createSignedBarChart,
    createWinRateDonut,
    type McPathDisplay,
} from './backtest-charts';
import { BACKTEST_PANEL_ID } from './script-panel';
import { scriptOnChart } from './script-library';
import { isStrategy, scriptStore } from './script-store';
import { editStrategyValues, type Values } from './strategy-values';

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
const DAY = 86_400_000;
/** Real-time Simulation refresh cadence while a backtest is running. */
const LIVE_REFRESH_MS = 500;
/** Rotating status phrase cadence while a backtest is running. */
const STATUS_PHRASE_MS = 2400;

const LOADING_PHRASES = ['Loading assets…', 'Pulling market data…', 'Preparing history…'] as const;
const RUNNING_PHRASES = ['Running the strat…', 'Sleuthing…', 'Investigating…', 'Testing setups…', 'Crunching numbers…', 'Checking the tape…'] as const;

const TIMEFRAME_CHOICES = ['1', '3', '5', '15', '30', '45', '60', '120', '180', '240', 'D', 'W'] as const;

const PRESETS = [
    { value: '1M', label: '1M', months: 1 },
    { value: '3M', label: '3M', months: 3 },
    { value: '6M', label: '6M', months: 6 },
    { value: '1Y', label: '1Y', months: 12 },
    { value: 'YTD', label: 'YTD', months: -1 },
    { value: 'custom', label: 'Custom', months: 0 },
] as const;

type Tab = 'performance' | 'analysis' | 'log' | 'simulation' | 'sweep';
type SweepView = 'all' | 'best' | 'matrix';

interface SweepConfig {
    on: boolean;
    ranges: Record<string, SweepRange>;
    choices?: Record<string, InputValue[]>;
}

interface Settings {
    strategy?: string;
    preset: string;
    from?: string;
    to?: string;
    tab: Tab;
    rankBy: RankBy;
    symbols: string[];
    timeframes: string[];
    sweep: Record<string, SweepConfig>;
    /** Each strategy's backtest inputs and properties, apart from any chart it is on. */
    values: Record<string, { inputs: Values; props: Values }>;
}

function loadSettings(): Settings {
    const v = readJson(SETTINGS_KEY) as Partial<Settings> | null;
    const strList = (raw: unknown): string[] => (Array.isArray(raw) ? raw.filter((x): x is string => typeof x === 'string' && x.length > 0) : []);
    const validTabs: Tab[] = ['performance', 'analysis', 'log', 'simulation', 'sweep'];
    const rawTab = v?.tab === ('overview' as string) ? 'performance' : v?.tab === ('trades' as string) ? 'log' : v?.tab === ('report' as string) ? 'analysis' : v?.tab;
    return {
        ...(typeof v?.strategy === 'string' ? { strategy: v.strategy } : {}),
        preset: PRESETS.some((p) => p.value === v?.preset) ? v!.preset! : '3M',
        ...(typeof v?.from === 'string' ? { from: v.from } : {}),
        ...(typeof v?.to === 'string' ? { to: v.to } : {}),
        tab: validTabs.includes(rawTab as Tab) ? (rawTab as Tab) : 'performance',
        rankBy: RANKINGS.some((r) => r.value === v?.rankBy) ? v!.rankBy! : 'net',
        symbols: strList(v?.symbols),
        timeframes: strList(v?.timeframes),
        sweep: v?.sweep && typeof v.sweep === 'object' ? v.sweep : {},
        values: v?.values && typeof v.values === 'object' ? v.values : {},
    };
}

const STYLE = `
/* Panel surface inherits Zentra's elevated tool-panel surface with sunken 10px cards inside. */
.vela-panel-body:has(> .zb) { padding:0; overflow:hidden; }
.vela-panel-body > .zj.zb { --zj-card:var(--vela-surface-sunken); container-type:inline-size; display:flex; flex-direction:column; height:100%; min-height:0; font:13px/1.4 var(--vela-font, sans-serif); color:var(--vela-fg); font-variant-numeric:tabular-nums; }
.zb .zj-card { border:0; border-radius:10px; padding:12px 14px; gap:10px; }
.zb-sv { display:flex; flex-direction:column; gap:6px; min-width:340px; max-height:60vh; overflow:auto; }
.zb-sv-head { font-weight:600; color:var(--vela-fg-bright); margin-top:6px; }
.zb-sv-group { font-size:11px; color:var(--vela-fg-muted); text-transform:uppercase; letter-spacing:.04em; margin-top:4px; }
.zb-sv-row { display:grid; grid-template-columns:1fr 170px; align-items:center; gap:10px; font-size:12.5px; }
.zb-subcard { background:var(--vela-surface-elev); border:1px solid var(--vela-border); border-radius:8px; padding:10px 12px; min-width:0; }

/* Persistent compact header (1 row wide, clean 2-row stack <= 640px) */
.zb-topbar { display:flex; align-items:center; justify-content:space-between; gap:8px; padding:8px 12px; border-bottom:1px solid var(--vela-border); flex:none; }
.zb-topbar-left { display:flex; align-items:center; gap:7px; min-width:0; flex:1 1 auto; }
.zb-topbar-actions { display:flex; align-items:center; gap:6px; flex:0 0 auto; }
.zb-topbar-right-group { display:flex; align-items:center; gap:6px; }
.zb-sym-badge { font-weight:600; font-size:12.5px; color:var(--vela-fg-bright); white-space:nowrap; flex:none; }
.zb-tf-badge { font-size:11px; font-weight:500; padding:1px 6px; border-radius:5px; background:var(--vela-active); color:var(--vela-fg-bright); white-space:nowrap; flex:none; }
.zb-strat-btn { all:unset; box-sizing:border-box; display:inline-flex; align-items:center; gap:5px; min-width:0; flex:1 1 auto; max-width:100%; padding:4px 7px; margin:-4px 0; border-radius:7px; cursor:pointer; font-weight:500; font-size:12.5px; color:var(--vela-fg-bright); }
.zb-strat-btn:hover, .zb-strat-btn[aria-expanded='true'] { background:var(--vela-hover); }
.zb-strat-btn:focus-visible { box-shadow:0 0 0 2px var(--vela-focus); }
.zb-strat-btn > span:first-child { overflow:hidden; text-overflow:ellipsis; white-space:nowrap; min-width:0; }
.zb-range-pill { all:unset; box-sizing:border-box; flex:none; padding:3px 8px; border-radius:6px; border:1px solid var(--vela-border); background:var(--vela-surface-sunken); color:var(--vela-fg-muted); font-size:11.5px; cursor:pointer; white-space:nowrap; }
.zb-range-pill:hover { border-color:var(--vela-border-strong); color:var(--vela-fg-bright); }
.zb-hbtn { all:unset; box-sizing:border-box; display:inline-flex; align-items:center; gap:5px; padding:5px 9px; border-radius:7px; border:1px solid var(--vela-border); color:var(--vela-fg-bright); font-size:12px; font-weight:500; cursor:pointer; white-space:nowrap; }
.zb-hbtn:hover { background:var(--vela-hover); border-color:var(--vela-border-strong); }
.zb-hbtn:focus-visible { box-shadow:0 0 0 2px var(--vela-focus); }
.zb-hbtn[data-active='true'] { background:color-mix(in srgb, var(--vela-accent) 16%, transparent); border-color:var(--vela-accent); }
.zb-badge-pill { font-size:10.5px; padding:0 5px; border-radius:999px; background:color-mix(in srgb, var(--vela-accent) 20%, transparent); color:var(--vela-fg-bright); }
.zb-badge-solid { font-size:10.5px; padding:0 5px; border-radius:999px; background:var(--vela-accent); color:var(--vela-fg-on-fill, #fff); font-weight:600; }

/* Collapsible Setup Drawer */
.zb-drawer { flex:none; background:var(--vela-surface-sunken); border-bottom:1px solid var(--vela-border); padding:10px 12px; gap:8px; max-height:55%; overflow-y:auto; }
.zb-drawer:where(:not([hidden])) { display:flex; flex-direction:column; }
.zb-setup-grid { display:grid; grid-template-columns:repeat(2, minmax(0, 1fr)); gap:8px; }
.zb-sec-head { display:flex; align-items:center; justify-content:space-between; gap:8px; margin-bottom:6px; }
.zb-sec-title { font-size:10.5px; font-weight:600; letter-spacing:.07em; text-transform:uppercase; color:var(--vela-fg-muted); }
.zb-link-btn { all:unset; font-size:11.5px; color:var(--vela-accent); cursor:pointer; white-space:nowrap; }
.zb-link-btn:hover { text-decoration:underline; }
.zb-muted-btn { all:unset; font-size:11.5px; color:var(--vela-fg-muted); cursor:pointer; white-space:nowrap; }
.zb-muted-btn:hover { color:var(--vela-fg-bright); text-decoration:underline; }
.zb-line { display:flex; align-items:center; gap:6px; min-width:0; }
.zb-pick { all:unset; box-sizing:border-box; flex:1; min-width:0; display:flex; align-items:center; gap:6px; padding:5px 8px; border:1px solid var(--vela-border); border-radius:7px; background:var(--vela-surface-sunken); cursor:pointer; font-size:12px; color:var(--vela-fg-bright); }
.zb-pick:hover, .zb-pick[aria-expanded='true'] { border-color:var(--vela-border-strong); }
.zb-pick > span:not(.vela-icon) { flex:1; text-align:left; overflow:hidden; text-overflow:ellipsis; white-space:nowrap; }
.zb-drop { all:unset; box-sizing:border-box; flex:none; align-items:center; gap:4px; padding:5px 8px; border:1px solid var(--vela-border); border-radius:7px; background:var(--vela-surface-sunken); cursor:pointer; font-size:12px; color:var(--vela-fg-bright); white-space:nowrap; }
.zb-drop:where(:not([hidden])) { display:flex; }
.zb-drop:hover, .zb-drop[aria-expanded='true'] { border-color:var(--vela-border-strong); }
.zb-presets { display:flex; flex-wrap:wrap; gap:4px; margin-bottom:6px; }
.zb-dates { display:flex; flex-wrap:wrap; align-items:center; gap:6px; }
.zb-date-field { display:flex; align-items:center; gap:5px; flex:1 1 130px; min-width:0; font-size:11.5px; color:var(--vela-fg-muted); }
.zb-date-input { box-sizing:border-box; flex:1; min-width:0; padding:4px 7px; border:1px solid var(--vela-border); border-radius:6px; background:var(--vela-surface-sunken); color:var(--vela-fg-bright); font:12px/1.3 var(--vela-font, sans-serif); }
.zb-date-input:focus { outline:none; border-color:var(--vela-accent); }

/* Popovers for multi-symbol and multi-timeframe picking */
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
.zb-pop-list { display:flex; flex-direction:column; max-height:210px; overflow-y:auto; gap:2px; }
.zb-pop-item { all:unset; box-sizing:border-box; display:flex; align-items:center; gap:8px; width:100%; padding:5px 7px; border-radius:6px; cursor:pointer; }
.zb-pop-item:hover { background:var(--vela-hover); }
.zb-pop-item[aria-selected='true'] { background:color-mix(in srgb, var(--vela-accent) 14%, transparent); color:var(--vela-fg-bright); }
.zb-pop-check { flex:none; width:14px; height:14px; border:1px solid var(--vela-border-strong); border-radius:4px; display:inline-flex; align-items:center; justify-content:center; font-size:10px; }
.zb-pop-item[aria-selected='true'] .zb-pop-check { background:var(--vela-accent); border-color:var(--vela-accent); color:var(--vela-fg-on-fill, #fff); }
.zb-pop-sym { font-weight:500; color:var(--vela-fg-bright); white-space:nowrap; }
.zb-pop-desc { flex:1; min-width:0; overflow:hidden; text-overflow:ellipsis; white-space:nowrap; font-size:11px; color:var(--vela-fg-muted); text-align:right; }
.zb-pop-empty { padding:12px 6px; text-align:center; font-size:11.5px; color:var(--vela-fg-muted); }
.zb-tf-grid { display:grid; grid-template-columns:repeat(4, minmax(0, 1fr)); gap:4px; }

/* Chips & numeric inputs */
.zb-chip { all:unset; box-sizing:border-box; display:inline-flex; align-items:center; justify-content:center; padding:3px 7px; border:1px solid var(--vela-border); border-radius:6px; background:var(--vela-surface-elev); color:var(--vela-fg-muted); font:inherit; font-size:11.5px; cursor:pointer; white-space:nowrap; }
.zb-chip:hover { border-color:var(--vela-border-strong); color:var(--vela-fg-bright); }
.zb-chip[aria-pressed='true'] { background:color-mix(in srgb, var(--vela-accent) 18%, transparent); border-color:var(--vela-accent); color:var(--vela-fg-bright); font-weight:500; }
.zb-chips { grid-column:2 / -1; display:flex; flex-wrap:wrap; gap:4px; }
.zb-sweep-head { display:flex; align-items:center; justify-content:space-between; gap:8px; font-size:12px; }
.zb-sweep-rows:where(:not([hidden])) { display:grid; }
.zb-sweep-rows { grid-template-columns:minmax(0, 1fr) repeat(3, 58px); gap:4px 6px; align-items:center; font-size:12px; margin-top:6px; padding-top:6px; border-top:1px solid var(--vela-border); }
.zb-sweep-rows > span { overflow:hidden; text-overflow:ellipsis; white-space:nowrap; color:var(--vela-fg-muted); }
.zb-sweep-rows > .zb-col { font-size:10px; letter-spacing:.06em; text-transform:uppercase; }
.zb-sweep-rows > .zb-col-wide { grid-column:2 / -1; }
.zb-num { box-sizing:border-box; width:100%; min-width:0; padding:3px 6px; border:1px solid var(--vela-border); border-radius:6px; background:var(--vela-surface-sunken); color:var(--vela-fg-bright); font:inherit; font-size:12px; -moz-appearance:textfield; appearance:textfield; }
.zb-num::-webkit-inner-spin-button, .zb-num::-webkit-outer-spin-button { -webkit-appearance:none; margin:0; }
.zb-num:focus { outline:none; border-color:var(--vela-accent); }
.zb-num::placeholder { color:var(--vela-fg-faint); }
.zb-sweep-note { font-size:11px; color:var(--vela-fg-muted); margin-top:4px; }
.zb-sweep-note[data-kind=warn] { color:var(--vela-warning, #e5a00d); }
.zb-sweep-note[data-kind=error] { color:var(--zj-loss); }
.zb-drawer-foot { display:flex; flex-wrap:wrap; align-items:center; justify-content:space-between; gap:8px; }
.zb-status { display:flex; align-items:center; gap:6px; min-height:16px; font-size:11.5px; color:var(--vela-fg-muted); min-width:0; }
.zb-status > span { overflow:hidden; text-overflow:ellipsis; white-space:nowrap; }
.zb-status::before { content:''; flex:none; width:6px; height:6px; border-radius:50%; background:var(--vela-fg-faint); }
.zb-status[data-kind=busy]::before { background:var(--vela-accent); animation:zb-pulse 1s ease-in-out infinite; }
.zb-status[data-kind=warn] { color:var(--vela-warning, #e5a00d); }
.zb-status[data-kind=warn]::before { background:var(--vela-warning, #e5a00d); }
.zb-status[data-kind=error] { color:var(--zj-loss); }
.zb-status[data-kind=error]::before { background:var(--zj-loss); }
@keyframes zb-pulse { 50% { opacity:.25; } }
.zb-mini-status { flex:none; padding:4px 12px; border-bottom:1px solid var(--vela-border); background:var(--vela-surface-sunken); }
.zb-mini-status:where(:not([hidden])) { display:flex; align-items:center; justify-content:space-between; gap:8px; }

/* Tabs strip & pages */
.zb-tabbar { flex:none; display:flex; align-items:center; justify-content:space-between; gap:10px; padding:0 12px; border-bottom:1px solid var(--vela-border); overflow-x:auto; }
.zb-tabbar:where([hidden]) { display:none; }
.zb-tabs { flex:1; min-width:0; }
.zb-run-pill { font-size:11px; color:var(--vela-fg-muted); white-space:nowrap; flex:none; }
.zb-run-pill strong { color:var(--vela-fg-bright); font-weight:600; }
.zb-page { flex:1; min-height:0; overflow:auto; padding:12px; }
.zb-page:where(:not([hidden])) { display:flex; flex-direction:column; gap:12px; }

/* Charts & Grids */
.zb-canvas { width:100%; height:100%; display:block; }
.zb-mc-canvas { cursor:crosshair; }
.zb-chart-box { position:relative; width:100%; min-width:0; }
.zb-h-220 { height:220px; }
.zb-h-210 { height:210px; }
.zb-h-185 { height:185px; }
.zb-h-175 { height:175px; }
.zb-grid-2 { display:grid; grid-template-columns:repeat(2, minmax(0, 1fr)); gap:12px; }
.zb-kpi-5 { display:grid; grid-template-columns:repeat(5, minmax(0, 1fr)); gap:10px; }
.zb-kpi-7 { display:grid; grid-template-columns:repeat(7, minmax(0, 1fr)); gap:10px; }
.zb-kpi-item { min-width:0; }
.zb-kpi-lbl { font-size:10px; font-weight:600; letter-spacing:.06em; text-transform:uppercase; color:var(--vela-fg-muted); overflow:hidden; text-overflow:ellipsis; white-space:nowrap; }
.zb-kpi-val { font-size:14px; font-weight:600; color:var(--vela-fg-bright); margin-top:2px; overflow:hidden; text-overflow:ellipsis; white-space:nowrap; }
.zb-kpi-sub { font-size:11px; font-weight:400; color:var(--vela-fg-muted); margin-left:4px; }
.zb-card-head { display:flex; flex-wrap:wrap; align-items:center; justify-content:space-between; gap:8px; }
.zb-card-title { font-size:12.5px; font-weight:600; color:var(--vela-fg-bright); }
.zb-card-sub { font-size:11.5px; color:var(--vela-fg-muted); }
.zb-legend { display:flex; flex-wrap:wrap; align-items:center; gap:6px 14px; font-size:11.5px; color:var(--vela-fg-muted); }
.zb-leg-item { display:inline-flex; align-items:center; gap:5px; }
.zb-leg-sq { width:9px; height:9px; border-radius:2px; display:inline-block; }
.zb-leg-dot { width:8px; height:8px; border-radius:50%; display:inline-block; }
.zb-leg-dash { width:12px; height:0; border-top:2px dashed currentColor; display:inline-block; }
.zb-leg-line { width:12px; height:0; border-top:1.5px solid currentColor; display:inline-block; }
.zb-donut-wrap { display:flex; align-items:center; justify-content:center; gap:24px; height:185px; }
.zb-donut-canvas { width:150px; height:150px; flex:none; }
.zb-donut-legend { display:flex; flex-direction:column; gap:10px; font-size:12px; }
.zb-donut-stat { display:flex; align-items:flex-start; gap:7px; }
.zb-donut-stat b { display:block; color:var(--vela-fg-bright); font-weight:600; line-height:1.2; }
.zb-donut-stat small { color:var(--vela-fg-muted); font-size:11px; }

/* Tables */
.zb-table-wrap { overflow-x:auto; min-width:0; }
.zb-tbl { width:100%; border-collapse:collapse; font-size:12px; }
.zb-tbl th { padding:7px 8px; text-align:right; font-size:11px; font-weight:500; color:var(--vela-fg-muted); border-bottom:1px solid var(--vela-border); white-space:nowrap; }
.zb-tbl td { padding:7px 8px; text-align:right; border-bottom:1px solid var(--vela-border-faint, var(--vela-border)); color:var(--vela-fg-bright); white-space:nowrap; }
.zb-tbl th:first-child, .zb-tbl td:first-child { text-align:left; }
.zb-tbl tr:last-child td { border-bottom:0; }
.zb-tbl td.zb-m { color:var(--vela-fg-muted); }
.zb-tbl tr.zb-subhead td { padding-top:12px; font-weight:600; color:var(--vela-fg-bright); border-bottom:1px solid var(--vela-border); text-align:left; }
.zb-tbl tbody tr.zb-click { cursor:pointer; }
.zb-tbl tbody tr.zb-click:hover { background:var(--vela-hover); }
.zb-tbl tbody tr[data-selected='true'] { background:color-mix(in srgb, var(--vela-accent) 16%, transparent); }
.zb-tbl th.zb-left, .zb-tbl td.zb-left { text-align:left; }
.zb-tbl th.zb-sort { cursor:pointer; user-select:none; }
.zb-tbl th.zb-sort:hover { color:var(--vela-fg-bright); }
.zb-side-pill { display:inline-block; padding:1px 6px; border-radius:4px; font-size:10.5px; font-weight:500; margin-left:5px; }
.zb-side-long { background:color-mix(in srgb, var(--zj-profit) 18%, transparent); color:var(--zj-profit); }
.zb-side-short { background:color-mix(in srgb, var(--zj-loss) 18%, transparent); color:var(--zj-loss); }
.zb-trade-dt { font-size:11px; color:var(--vela-fg-muted); }
.zb-trade-px { font-weight:500; color:var(--vela-fg-bright); }
.zb-reason { font-size:10px; opacity:.75; margin-left:4px; }

/* Trading Calendar (53-week fluid full-width, zero overflow) */
.zb-cal-head { display:flex; flex-wrap:wrap; align-items:center; justify-content:space-between; gap:8px; }
.zb-cal-title-wrap { display:flex; flex-wrap:wrap; align-items:baseline; gap:4px 10px; min-width:0; }
.zb-cal-title { font-size:11px; font-weight:600; letter-spacing:.08em; text-transform:uppercase; color:var(--vela-fg-muted); }
.zb-cal-meta { font-size:11.5px; color:var(--vela-fg-muted); overflow-wrap:anywhere; }
.zb-cal-meta strong { color:var(--vela-fg-bright); font-weight:600; }
.zb-cal-wrap { overflow-x:auto; padding-bottom:2px; }
.zb-cal-board { display:grid; grid-template-columns:28px minmax(0, 1fr); gap:4px 8px; min-width:640px; width:100%; }
.zb-cal-months { display:grid; grid-template-columns:repeat(var(--zb-cal-cols, 53), minmax(0, 1fr)); gap:3px; font-size:10.5px; color:var(--vela-fg-muted); }
.zb-cal-months > span { white-space:nowrap; }
.zb-cal-days { display:grid; grid-template-rows:repeat(7, 1fr); gap:3px; font-size:10px; color:var(--vela-fg-muted); align-items:center; }
.zb-cal-days > span:nth-child(1) { grid-row:1; }
.zb-cal-days > span:nth-child(2) { grid-row:3; }
.zb-cal-days > span:nth-child(3) { grid-row:5; }
.zb-cal-cells { display:grid; grid-template-columns:repeat(var(--zb-cal-cols, 53), minmax(0, 1fr)); grid-template-rows:repeat(7, 1fr); gap:3px; }
.zb-cal-cell, .zb-cal-swatch { display:block; border-radius:2.5px; background:color-mix(in srgb, var(--vela-fg) 8%, transparent); }
.zb-cal-cell { width:100%; aspect-ratio:1; transition:transform .08s ease; cursor:pointer; }
.zb-cal-cell:hover { transform:scale(1.22); }
.zb-cal-swatch { width:10px; height:10px; }
.zb-cal-card [data-kind='count'][data-level='1'] { background:color-mix(in srgb, var(--vela-accent) 30%, var(--zj-card)); }
.zb-cal-card [data-kind='count'][data-level='2'] { background:color-mix(in srgb, var(--vela-accent) 55%, var(--zj-card)); }
.zb-cal-card [data-kind='count'][data-level='3'] { background:color-mix(in srgb, var(--vela-accent) 78%, var(--zj-card)); }
.zb-cal-card [data-kind='count'][data-level='4'] { background:var(--vela-accent); }
.zb-cal-card [data-kind='profit'][data-level='1'] { background:color-mix(in srgb, var(--zj-profit) 38%, var(--zj-card)); }
.zb-cal-card [data-kind='profit'][data-level='2'] { background:color-mix(in srgb, var(--zj-profit) 68%, var(--zj-card)); }
.zb-cal-card [data-kind='profit'][data-level='3'] { background:var(--zj-profit); }
.zb-cal-card [data-kind='loss'][data-level='1'] { background:color-mix(in srgb, var(--zj-loss) 38%, var(--zj-card)); }
.zb-cal-card [data-kind='loss'][data-level='2'] { background:color-mix(in srgb, var(--zj-loss) 68%, var(--zj-card)); }
.zb-cal-card [data-kind='loss'][data-level='3'] { background:var(--zj-loss); }
.zb-cal-foot { display:flex; flex-wrap:wrap; align-items:center; justify-content:space-between; gap:8px; font-size:11px; color:var(--vela-fg-muted); }
.zb-cal-stats { display:flex; flex-wrap:wrap; gap:6px 14px; }
.zb-cal-stats strong { color:var(--vela-fg-bright); font-weight:600; }
.zb-cal-legend { display:flex; align-items:center; gap:4px; }

/* Simulation controls & pinned run inspector */
.zb-mc-controls { display:flex; flex-wrap:wrap; align-items:center; gap:8px 14px; font-size:12px; }
.zb-mc-ctrl { display:inline-flex; align-items:center; gap:6px; color:var(--vela-fg-muted); }
.zb-mc-mult { width:52px; text-align:center; }
.zb-mc-quick { display:flex; flex-wrap:wrap; align-items:center; gap:4px; }
.zb-mc-pinned { font-size:11.5px; color:var(--vela-fg-muted); }
.zb-mc-pinned:where(:not([hidden])) { display:flex; flex-wrap:wrap; align-items:center; justify-content:space-between; gap:8px; }
.zb-mc-pinned-items { display:flex; flex-wrap:wrap; align-items:center; gap:6px 14px; }
.zb-mc-pinned strong { color:var(--vela-fg-bright); }
.zb-mc-note { font-size:11px; line-height:1.5; color:var(--vela-fg-muted); margin:0; }
.zb-live-tag { display:inline-flex; align-items:center; gap:5px; font-size:11px; font-weight:500; color:var(--vela-accent); padding:1px 7px; border-radius:999px; background:color-mix(in srgb, var(--vela-accent) 14%, transparent); }
.zb-live-tag:where([hidden]) { display:none; }
.zb-live-tag::before { content:''; width:6px; height:6px; border-radius:50%; background:var(--vela-accent); animation:zb-pulse 1s ease-in-out infinite; }

/* Sweep Runs toolbar + collapsible filter drawer */
.zb-sweep-bar { display:flex; flex-wrap:wrap; align-items:center; justify-content:space-between; gap:8px; }
.zb-sweep-bar-group { display:flex; flex-wrap:wrap; align-items:center; gap:6px; }
.zb-select { box-sizing:border-box; padding:4px 8px; border:1px solid var(--vela-border); border-radius:6px; background:var(--vela-surface-sunken); color:var(--vela-fg-bright); font:12px/1.3 var(--vela-font, sans-serif); cursor:pointer; }
.zb-select:focus { outline:none; border-color:var(--vela-accent); }
.zb-active-filters:where(:not([hidden])) { display:flex; flex-wrap:wrap; align-items:center; gap:5px; }
.zb-af-pill { all:unset; display:inline-flex; align-items:center; gap:5px; padding:2px 8px; border-radius:999px; font-size:11px; background:color-mix(in srgb, var(--vela-accent) 18%, transparent); color:var(--vela-fg-bright); cursor:pointer; }
.zb-af-pill:hover { background:color-mix(in srgb, var(--vela-accent) 28%, transparent); }
.zb-filter-drawer { gap:8px; }
.zb-filter-drawer:where(:not([hidden])) { display:flex; flex-direction:column; }
.zb-filter-row { display:flex; flex-wrap:wrap; align-items:center; gap:6px 12px; font-size:11.5px; color:var(--vela-fg-muted); }
.zb-filter-row.zb-sep { padding-top:8px; border-top:1px solid var(--vela-border); }
.zb-filter-num { display:inline-flex; align-items:center; gap:5px; }
.zb-filter-num input { width:58px; }
.zb-filter-chk { display:inline-flex; align-items:center; gap:5px; color:var(--vela-fg-bright); cursor:pointer; }
.zb-matrix-btn { all:unset; box-sizing:border-box; display:block; width:100%; padding:6px 8px; border-radius:6px; text-align:right; cursor:pointer; }
.zb-matrix-btn[data-tone='profit'] { background:color-mix(in srgb, var(--zj-profit) 16%, transparent); color:var(--zj-profit); }
.zb-matrix-btn[data-tone='loss'] { background:color-mix(in srgb, var(--zj-loss) 16%, transparent); color:var(--zj-loss); }
.zb-matrix-btn:hover { filter:brightness(1.1); }
.zb-matrix-sub { font-size:10.5px; color:var(--vela-fg-muted); margin-top:1px; }

/* Tooltip & Empty */
.zb-chart-tip { position:fixed; z-index:9000; pointer-events:none; background:var(--vela-surface-elev); color:var(--vela-fg); border:1px solid var(--vela-border-strong); border-radius:8px; padding:7px 10px; font:11.5px/1.45 var(--vela-font, sans-serif); box-shadow:var(--vela-shadow); max-width:250px; }
.zb-chart-tip[hidden] { display:none; }
.zb-tip-b { font-weight:600; color:var(--vela-fg-bright); }
.zb-tip-muted { color:var(--vela-fg-muted); }
.zb-tip-profit { color:var(--zj-profit); }
.zb-tip-loss { color:var(--zj-loss); }
.zb-tip-accent { color:var(--vela-accent); }
.zb-tip-warn { color:var(--vela-warning, #ff9800); }
.zb-tbl td.zb-empty-cell { text-align:center; padding:24px; color:var(--vela-fg-muted); }
.zb-empty { margin:auto; padding:24px; max-width:320px; text-align:center; color:var(--vela-fg-muted); font-size:12.5px; }
.zb-empty b { display:block; margin-bottom:4px; font-size:14px; font-weight:500; color:var(--vela-fg-bright); }

/* Container responsive breakpoints (handles 340px-400px right sidebar cleanly with zero overlap) */
@container (max-width: 820px) {
  .zb-kpi-7 { grid-template-columns:repeat(3, minmax(0, 1fr)); }
  .zb-kpi-5 { grid-template-columns:repeat(3, minmax(0, 1fr)); }
}
@container (max-width: 640px) {
  .zb-topbar { flex-wrap:wrap; gap:6px; padding:8px 10px; }
  .zb-topbar-left { flex:1 1 100%; }
  .zb-topbar-actions { flex:1 1 100%; justify-content:space-between; }
  .zb-hide-narrow { display:none !important; }
  .zb-grid-2, .zb-setup-grid { grid-template-columns:minmax(0, 1fr); }
  .zb-kpi-5, .zb-kpi-7 { grid-template-columns:repeat(2, minmax(0, 1fr)); }
}
`;

const isoDay = (t: number): string => {
    const d = new Date(t);
    return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`;
};
function parseLocalDay(iso: string, endOfDay: boolean): number {
    const m = /^(\d{4})-(\d{2})-(\d{2})$/.exec(iso.trim());
    if (!m) return Number.NaN;
    const d = endOfDay
        ? new Date(Number(m[1]), Number(m[2]) - 1, Number(m[3]), 23, 59, 59, 999)
        : new Date(Number(m[1]), Number(m[2]) - 1, Number(m[3]), 0, 0, 0, 0);
    return d.getTime();
}
const shortDate = (t: number): string => new Date(t).toLocaleDateString('en-US', { day: 'numeric', month: 'short', year: 'numeric' });
const shortDateNoYear = (t: number): string => new Date(t).toLocaleDateString('en-US', { day: 'numeric', month: 'short' });
const tfLabel = (tf: string): string => (/^\d+$/.test(tf) ? (Number(tf) % 60 === 0 ? `${Number(tf) / 60}h` : `${tf}m`) : tf);
const displaySymbol = (sym: string): string => sym.replace(/^[^:]*:/, '');
const count = (n: number, one: string): string => `${n.toLocaleString('en-US')} ${one}${n === 1 ? '' : 's'}`;
const valueText = (v: InputValue): string => (typeof v === 'boolean' ? (v ? 'True' : 'False') : String(v));

function fmtUsd(v: number, isSigned = false): string {
    return `${v > 0 ? (isSigned ? '+' : '') : v < 0 ? '−' : ''}${money(Math.abs(v))} USD`;
}

function fmtCagr(v: number | null): string {
    if (v === null || !Number.isFinite(v)) return '—';
    const p = v * 100;
    if (Math.abs(p) >= 1_000_000) return `${(p / 1_000_000).toFixed(1)}M%`;
    if (Math.abs(p) >= 10_000) return `${(p / 1_000).toFixed(1)}k%`;
    return `${p.toFixed(2)}%`;
}

function fmtTradeTime(ts: number, compact = false): string {
    const d = new Date(ts);
    if (compact) return d.toLocaleString('en-US', { month: 'short', day: '2-digit', hour: '2-digit', minute: '2-digit', hour12: false });
    return d.toLocaleString('en-US', { weekday: 'short', month: 'short', day: '2-digit', year: 'numeric', hour: '2-digit', minute: '2-digit', hour12: false });
}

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

interface CompletedTestContext {
    source: string;
    propValues: Record<string, InputValue>;
    props: StrategyProps;
    settingsNote: string;
    symbols: string[];
    timeframes: string[];
    totalTested: number;
}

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
    registerIcon(
        'desktop-export',
        '<svg viewBox="0 0 16 16" width="1em" height="1em" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round"><path d="M8 2.5v7.5m0 0L5.2 7.2M8 10l2.8-2.8M3 12.5h10"/></svg>',
    );
    registerIcon(
        'desktop-filter',
        '<svg viewBox="0 0 16 16" width="1em" height="1em" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linecap="round"><path d="M2.5 4h11M4.5 8h7M6.5 12h3"/></svg>',
    );

    registerSidePanel({
        id: BACKTEST_PANEL_ID,
        title: 'Backtest',
        icon: 'desktop-backtest',
        maximizable: true,
        width: 400,
        resizable: true,
        minWidth: 340,
        mount(ctx, body) {
            injectStyles('zentra-journal-style', JOURNAL_STYLE);
            injectStyles('zentra-backtest-style', STYLE);

            const runner = createBacktestRunner();
            const settings = loadSettings();
            const save = () => writeJson(SETTINGS_KEY, settings);
            const tip = createChartTooltip(ctx.host);

            let chart: Vela | undefined;
            let runId = 0;
            let detailId = 0;
            let busy = false;
            let livePhase: 'loading' | 'running' = 'loading';
            let phraseIndex = 0;
            let phraseTimer: ReturnType<typeof setInterval> | null = null;
            let liveRefreshTimer: ReturnType<typeof setInterval> | null = null;
            let liveSim: LiveSimulationAccumulator | null = null;
            let liveCapital = 100_000;
            let setupOpen = true;
            let filtersOpen = false;
            let curveMode: 'equity' | 'drawdown' = 'equity';
            let offChart = () => {};

            let allRuns: MarketRun[] = [];
            let activeRun: MarketRun | null = null;
            let last: {
                report: BacktestReport;
                costs: number;
                refused: Array<{ time: number; reason: string }>;
                exitReasons: Array<[string, string]>;
                props: StrategyProps;
                symbol: string;
                timeframe: string;
            } | null = null;
            let testContext: CompletedTestContext | null = null;
            let sweptKeys: string[] = [];

            const barsCache = new Map<string, { at: number; list: OHLCV[] }>();
            const bestDetails = new Map<string, BacktestRunDetail>();
            const detailCache = new Map<string, BacktestRunDetail>();

            let testedKey = '';
            let testedStatus: { text: string; kind: 'info' | 'error' } = { text: '', kind: 'info' };
            let schema: { source: string; inputs: InputSchema[] } = { source: '', inputs: [] };
            let sweepRenderedKey = '';

            // Trades Log UI state
            let logSide: 'all' | 'long' | 'short' = 'all';
            let logOutcome: 'all' | 'win' | 'loss' = 'all';
            let logView: 'detailed' | 'compact' = 'detailed';
            let logSortCol: 'num' | 'openedAt' | 'net' | 'mfe' | 'mae' | 'cumNet' = 'num';
            let logSortDir: 'asc' | 'desc' = 'desc';

            // Monte Carlo UI state
            let mcMethod: MonteCarloMethod = 'resample';
            let mcMult = 2;
            let mcUnit: 'usd' | 'pct' = 'usd';
            let mcPathStyle: McPathDisplay = 'both';
            let mcOutMode: 'hist' | 'cum' = 'hist';
            let mcDdMode: 'hist' | 'cum' = 'hist';
            let mcPinnedIdx = -1;
            let mcResult: MonteCarloResult | null = null;

            // Sweep Runs UI state
            let sweepView: SweepView = 'all';
            const sweepFilter: SweepFilterState = defaultSweepFilter(settings.rankBy);

            // ── 1. Compact Persistent Header ────────────────────────────────────────────────────
            const hdrSym = el('span', 'zb-sym-badge', '—');
            const hdrTf = el('span', 'zb-tf-badge', '—');
            const pickText = el('span', '', 'Pick a strategy');
            const stratBtn = el('button', { type: 'button', className: 'zb-strat-btn', ariaLabel: 'Strategy' }, pickText, iconEl('chevron-down'));
            const stratMenu = new DropdownMenu({ trigger: stratBtn, host: ctx.host, items: [], minWidth: '240px', onSelect: (id) => choose(id) });

            const rangePill = el('button', { type: 'button', className: 'zb-range-pill zb-hide-narrow', title: 'Change date range' });
            const setupBadge = el('span', 'zb-badge-pill');
            setupBadge.hidden = true;
            const setupToggleBtn = el('button', { type: 'button', className: 'zb-hbtn', ariaLabel: 'Toggle backtest setup' }, iconEl('desktop-sliders'), el('span', '', 'Setup'), setupBadge, iconEl('chevron-down'));
            const runBtn = createButton({ text: 'Run', icon: 'desktop-backtest-play', variant: 'default', size: 'sm', onClick: () => void run() });
            const stopBtn = createButton({ text: 'Stop', icon: 'desktop-backtest-stop', variant: 'destructive', size: 'sm', onClick: () => stopRun() });
            stopBtn.el.hidden = true;

            const exportBtn = el('button', { type: 'button', className: 'zb-hbtn', ariaLabel: 'Export report' }, iconEl('desktop-export'), el('span', 'zb-hide-narrow', 'Export'), iconEl('chevron-down'));
            const exportMenu = new DropdownMenu({
                trigger: exportBtn,
                host: ctx.host,
                items: [
                    { id: 'html', label: 'HTML Report (.html)' },
                    { id: 'xlsx', label: 'Excel Workbook (.xlsx)' },
                    { id: 'xml', label: 'SpreadsheetML XML (.xml)' },
                ],
                minWidth: '210px',
                onSelect: (fmt) => runExport(fmt as 'html' | 'xlsx' | 'xml'),
            });

            const topbar = el(
                'div',
                'zb-topbar',
                el('div', 'zb-topbar-left', hdrSym, hdrTf, stratBtn, rangePill),
                el('div', 'zb-topbar-actions', setupToggleBtn, el('div', 'zb-topbar-right-group', runBtn.el, stopBtn.el, exportBtn)),
            );

            // ── 2. Collapsible Setup Drawer ─────────────────────────────────────────────────────
            const symbolsText = el('span');
            const symbolsBtn = el('button', { type: 'button', className: 'zb-pick', ariaLabel: 'Symbols' }, symbolsText, iconEl('chevron-down'));
            const tfsText = el('span');
            const tfsBtn = el('button', { type: 'button', className: 'zb-drop', ariaLabel: 'Timeframes' }, tfsText, iconEl('chevron-down'));
            const propsLinkBtn = el('button', { type: 'button', className: 'zb-link-btn', textContent: 'Inputs & Properties…' });
            propsLinkBtn.addEventListener('click', () => void openProps());

            const marketsCard = el(
                'div',
                'zb-subcard',
                el('div', 'zb-sec-head', el('span', 'zb-sec-title', 'Markets & Properties'), propsLinkBtn),
                el('div', 'zb-line', symbolsBtn, tfsBtn),
            );

            const rangeSpanNote = el('span', 'zb-card-sub');
            const presetBtns = new Map<string, HTMLButtonElement>();
            const presetsWrap = el(
                'div',
                'zb-presets',
                ...PRESETS.map((p) => {
                    const b = el('button', { type: 'button', className: 'zb-chip', textContent: p.label });
                    b.addEventListener('click', () => {
                        settings.preset = p.value;
                        if (p.value === 'custom') {
                            const cur = range();
                            settings.from ??= isoDay(cur.from);
                            settings.to ??= isoDay(cur.to);
                        }
                        save();
                        renderRange();
                        syncStatus();
                    });
                    presetBtns.set(p.value, b);
                    return b;
                }),
            );
            const fromInput = el('input', { type: 'date', className: 'zb-date-input', ariaLabel: 'From date' });
            const toInput = el('input', { type: 'date', className: 'zb-date-input', ariaLabel: 'To date' });
            const onDateEdit = () => {
                const f = fromInput.value;
                const t = toInput.value;
                if (!f && !t) return;
                settings.preset = 'custom';
                if (f) settings.from = f;
                if (t) settings.to = t;
                save();
                renderRange();
                syncStatus();
            };
            fromInput.addEventListener('change', onDateEdit);
            toInput.addEventListener('change', onDateEdit);

            const rangeCard = el(
                'div',
                'zb-subcard',
                el('div', 'zb-sec-head', el('span', 'zb-sec-title', 'Date Range'), rangeSpanNote),
                presetsWrap,
                el(
                    'div',
                    'zb-dates',
                    el('label', 'zb-date-field', el('span', '', 'From'), fromInput),
                    el('label', 'zb-date-field', el('span', '', 'To'), toInput),
                ),
            );

            const sweepSwitch = createSwitch({
                size: 'sm',
                label: 'Optimize / Sweep inputs',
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
            const sweepBox = el(
                'div',
                'zb-subcard',
                el('div', 'zb-sweep-head', el('span', 'zb-sec-title', 'Optimize / Sweep Inputs'), sweepSwitch.el),
                sweepRows,
                sweepNote,
            );

            const statusText = el('span');
            const status = el('div', 'zb-status', statusText);
            const hideSetupBtn = el('button', { type: 'button', className: 'zb-muted-btn', textContent: 'Hide setup ↑' });
            const setupDrawer = el(
                'div',
                'zb-drawer',
                el('div', 'zb-setup-grid', marketsCard, rangeCard),
                sweepBox,
                el('div', 'zb-drawer-foot', status, hideSetupBtn),
            );

            // Slim busy/error status bar when setup drawer is collapsed
            const miniStatusText = el('span');
            const miniStatus = el('div', 'zb-status', miniStatusText);
            const miniStatusBar = el('div', 'zb-mini-status', miniStatus);
            miniStatusBar.hidden = true;

            const setSetupOpen = (open: boolean) => {
                setupOpen = open;
                setupDrawer.hidden = !open;
                setupToggleBtn.setAttribute('aria-expanded', String(open));
                setupToggleBtn.dataset.active = String(open);
                syncMiniStatus();
            };
            const syncMiniStatus = () => {
                const showMini = !setupOpen && (busy || status.dataset.kind === 'error' || status.dataset.kind === 'warn');
                miniStatusBar.hidden = !showMini;
            };
            setupToggleBtn.addEventListener('click', () => setSetupOpen(!setupOpen));
            hideSetupBtn.addEventListener('click', () => setSetupOpen(false));
            rangePill.addEventListener('click', () => setSetupOpen(true));

            // ── 3. Tab Strip (5 Tabs) ───────────────────────────────────────────────────────────
            const activeRunPill = el('span', 'zb-run-pill zb-hide-narrow');

            // ── TAB 1: PERFORMANCE ──────────────────────────────────────────────────────────────
            const curveToggle = createToggleGroup({
                items: [
                    { value: 'equity', label: 'Net P&L' },
                    { value: 'drawdown', label: 'Drawdown' },
                ],
                defaultValue: 'equity',
                size: 'sm',
                label: 'Curve',
                onValueChange: (v) => {
                    if (v !== 'equity' && v !== 'drawdown') return;
                    curveMode = v;
                    renderEquityCurve();
                },
            });
            const equityChart = createEquityAreaChart(ctx.host, tip);
            const kpiBar = el('div', 'zb-subcard zb-kpi-5');
            const heroCard = card(
                '',
                el('div', 'zb-card-head', el('span', 'zb-card-title', 'Equity Curve'), curveToggle.el),
                el('div', 'zb-chart-box zb-h-220', equityChart.el),
                kpiBar,
            );

            const dailyChart = createSignedBarChart(ctx.host, tip);
            const weekdayChart = createSignedBarChart(ctx.host, tip);
            const perfTableBody = el('tbody');
            const legendPnL = () =>
                el(
                    'div',
                    'zb-legend',
                    el('span', 'zb-leg-item', el('i', 'zb-leg-sq'), 'Profit'),
                    el('span', 'zb-leg-item', el('i', 'zb-leg-sq'), 'Loss'),
                );
            const leg1 = legendPnL();
            (leg1.children[0]!.children[0] as HTMLElement).style.background = 'var(--zj-profit)';
            (leg1.children[1]!.children[0] as HTMLElement).style.background = 'var(--zj-loss)';
            const leg2 = legendPnL();
            (leg2.children[0]!.children[0] as HTMLElement).style.background = 'var(--zj-profit)';
            (leg2.children[1]!.children[0] as HTMLElement).style.background = 'var(--zj-loss)';

            const perfCard = card(
                '',
                el(
                    'div',
                    'zb-grid-2',
                    el('div', '', el('div', 'zb-card-title', 'Net Daily P&L (USD)'), el('div', 'zb-chart-box zb-h-175', dailyChart.el), leg1),
                    el('div', '', el('div', 'zb-card-title', 'Weekday Performance (USD)'), el('div', 'zb-chart-box zb-h-175', weekdayChart.el), leg2),
                ),
                el(
                    'div',
                    'zb-table-wrap',
                    el('table', 'zb-tbl', el('thead', '', el('tr', '', el('th', '', 'Metric'), el('th', '', 'All'), el('th', '', 'Long'), el('th', '', 'Short'))), perfTableBody),
                ),
            );

            const calendarCard = createTradingCalendarCard(tip);
            const assumedRows = el('div', 'zj-rows');
            const assumedCard = card('', el('div', 'zb-card-title', 'Account & Assumptions'), assumedRows);
            const perfPage = el('div', 'zb-page', heroCard, perfCard, calendarCard.el, assumedCard);

            // ── TAB 2: TRADES ANALYSIS ──────────────────────────────────────────────────────────
            const pnlHistChart = createPnlHistogramChart(ctx.host, tip);
            const winDonut = createWinRateDonut(ctx.host);
            const donutLegend = el('div', 'zb-donut-legend');
            const pnlLeg = el(
                'div',
                'zb-legend',
                el('span', 'zb-leg-item', el('i', 'zb-leg-dash'), 'Avg Winning Trade'),
                el('span', 'zb-leg-item', el('i', 'zb-leg-dash'), 'Avg Losing Trade'),
                el('span', 'zb-leg-item', el('i', 'zb-leg-dash'), 'Avg Trade'),
            );
            (pnlLeg.children[0]!.children[0] as HTMLElement).style.color = 'var(--zj-profit)';
            (pnlLeg.children[1]!.children[0] as HTMLElement).style.color = 'var(--zj-loss)';
            (pnlLeg.children[2]!.children[0] as HTMLElement).style.color = 'var(--vela-fg-bright)';

            const tradesAnalysisBody = el('tbody');
            const analysisTopCard = card(
                '',
                el(
                    'div',
                    'zb-grid-2',
                    el('div', '', el('div', 'zb-card-title', 'P&L Distribution (USD)'), el('div', 'zb-chart-box zb-h-185', pnlHistChart.el), pnlLeg),
                    el('div', '', el('div', 'zb-card-title', 'Win Rate'), el('div', 'zb-donut-wrap', el('div', 'zb-donut-canvas', winDonut.el), donutLegend)),
                ),
                el(
                    'div',
                    'zb-table-wrap',
                    el('table', 'zb-tbl', el('thead', '', el('tr', '', el('th', '', 'Trade Metric'), el('th', '', 'All'), el('th', '', 'Long'), el('th', '', 'Short'))), tradesAnalysisBody),
                ),
            );

            const scatterChart = createDurationScatterChart(ctx.host, tip);
            const scatterLeg = el(
                'div',
                'zb-legend',
                el('span', 'zb-leg-item', el('i', 'zb-leg-dot'), 'Profit'),
                el('span', 'zb-leg-item', el('i', 'zb-leg-dot'), 'Loss'),
                el('span', 'zb-leg-item', el('i', 'zb-leg-dash'), 'Trendline'),
            );
            (scatterLeg.children[0]!.children[0] as HTMLElement).style.background = 'var(--zj-profit)';
            (scatterLeg.children[1]!.children[0] as HTMLElement).style.background = 'var(--zj-loss)';
            const durationBody = el('tbody');
            const durationCard = card(
                '',
                el('div', 'zb-card-title', 'Duration vs P&L (USD)'),
                el('div', 'zb-chart-box zb-h-210', scatterChart.el),
                scatterLeg,
                el(
                    'div',
                    'zb-table-wrap',
                    el('table', 'zb-tbl', el('thead', '', el('tr', '', el('th', '', 'Duration & Frequency'), el('th', '', 'All'), el('th', '', 'Long'), el('th', '', 'Short'))), durationBody),
                ),
            );
            const analysisPage = el('div', 'zb-page', analysisTopCard, durationCard);

            // ── TAB 3: TRADES LOG ───────────────────────────────────────────────────────────────
            const logSideToggle = createToggleGroup({
                items: [
                    { value: 'all', label: 'All' },
                    { value: 'long', label: 'Long' },
                    { value: 'short', label: 'Short' },
                ],
                defaultValue: 'all',
                size: 'sm',
                label: 'Side filter',
                onValueChange: (v) => {
                    if (v === 'all' || v === 'long' || v === 'short') {
                        logSide = v;
                        renderTradesLog();
                    }
                },
            });
            const logOutcomeToggle = createToggleGroup({
                items: [
                    { value: 'all', label: 'All' },
                    { value: 'win', label: 'Winners' },
                    { value: 'loss', label: 'Losers' },
                ],
                defaultValue: 'all',
                size: 'sm',
                label: 'Outcome filter',
                onValueChange: (v) => {
                    if (v === 'all' || v === 'win' || v === 'loss') {
                        logOutcome = v;
                        renderTradesLog();
                    }
                },
            });
            const logViewToggle = createToggleGroup({
                items: [
                    { value: 'detailed', label: 'Detailed' },
                    { value: 'compact', label: 'Compact' },
                ],
                defaultValue: 'detailed',
                size: 'sm',
                label: 'View mode',
                onValueChange: (v) => {
                    if (v === 'detailed' || v === 'compact') {
                        logView = v;
                        renderTradesLog();
                    }
                },
            });
            const logHeadRow = el('tr');
            const logBody = el('tbody');
            const logCard = card(
                '',
                el(
                    'div',
                    'zb-card-head',
                    el('div', 'zb-sweep-bar-group', logSideToggle.el, logOutcomeToggle.el),
                    el('div', 'zb-sweep-bar-group', el('span', 'zb-card-sub', 'View Mode'), logViewToggle.el),
                ),
                el('div', 'zb-table-wrap', el('table', 'zb-tbl', el('thead', '', logHeadRow), logBody)),
            );
            const logPage = el('div', 'zb-page', logCard);

            // ── TAB 4: SIMULATION (MONTE CARLO) ─────────────────────────────────────────────────
            const mcMethodToggle = createToggleGroup({
                items: [
                    { value: 'resample', label: 'Resample' },
                    { value: 'shuffle', label: 'Shuffle' },
                ],
                defaultValue: 'resample',
                size: 'sm',
                label: 'Simulation method',
                onValueChange: (v) => {
                    if (v !== 'resample' && v !== 'shuffle') return;
                    mcMethod = v;
                    mcPinnedIdx = -1;
                    recomputeMonteCarlo();
                },
            });
            const mcDdToggle = createToggleGroup({
                items: [
                    { value: '1.5', label: '1.5× DD' },
                    { value: '2', label: '2× DD' },
                    { value: '3', label: '3× DD' },
                ],
                defaultValue: '2',
                size: 'sm',
                label: 'Drawdown multiplier',
                onValueChange: (v) => {
                    const n = Number(v);
                    if (!Number.isFinite(n) || n <= 0) return;
                    mcMult = n;
                    mcCustomMult.value = String(n);
                    recomputeMonteCarlo();
                },
            });
            const mcCustomMult = el('input', { type: 'number', step: '0.5', min: '0.5', value: '2', className: 'zb-num zb-mc-mult', ariaLabel: 'Custom drawdown multiplier' });
            mcCustomMult.addEventListener('change', () => {
                const n = Number(mcCustomMult.value);
                if (Number.isFinite(n) && n > 0) {
                    mcMult = n;
                    recomputeMonteCarlo();
                }
            });
            const mcUnitToggle = createToggleGroup({
                items: [
                    { value: 'usd', label: 'USD' },
                    { value: 'pct', label: '%' },
                ],
                defaultValue: 'usd',
                size: 'sm',
                label: 'Drawdown unit',
                onValueChange: (v) => {
                    if (v !== 'usd' && v !== 'pct') return;
                    mcUnit = v;
                    renderMonteCarlo();
                },
            });

            const mcControls = el(
                'div',
                'zb-mc-controls',
                el('span', 'zb-mc-ctrl', 'Method', mcMethodToggle.el),
                el('span', 'zb-mc-ctrl', 'Drawdown ≥', mcDdToggle.el, mcCustomMult, '×'),
                el('span', 'zb-mc-ctrl', 'Unit', mcUnitToggle.el),
            );
            const mcKpiBar = el('div', 'zj-card zb-kpi-7');

            const mcPinnedBar = el('div', 'zb-subcard zb-mc-pinned');
            mcPinnedBar.hidden = true;
            const mcQuickBtns = new Map<'best' | 'p95' | 'p5' | 'worst', HTMLButtonElement>();
            const mcQuickWrap = el(
                'div',
                'zb-mc-quick',
                ...(['best', 'p95', 'p5', 'worst'] as const).map((key) => {
                    const b = el('button', { type: 'button', className: 'zb-chip', textContent: key === 'best' ? 'Best' : key === 'worst' ? 'Worst' : key.toUpperCase() });
                    b.addEventListener('click', () => pickQuickMcPath(key));
                    mcQuickBtns.set(key, b);
                    return b;
                }),
            );
            const mcPathStyleToggle = createToggleGroup({
                items: [
                    { value: 'both', label: 'Paths + Bands' },
                    { value: 'paths', label: 'Paths' },
                    { value: 'bands', label: 'Bands' },
                ],
                defaultValue: 'both',
                size: 'sm',
                label: 'Simulated paths style',
                onValueChange: (v) => {
                    if (v === 'both' || v === 'paths' || v === 'bands') {
                        mcPathStyle = v;
                        mcPathsChart.setStyle(mcPathStyle);
                    }
                },
            });
            const mcPathsChart = createMonteCarloPathsChart(ctx.host, tip, (idx, path) => {
                mcPinnedIdx = idx;
                renderMcPinnedBar(path);
            });
            const mcPathsLeg = el(
                'div',
                'zb-legend',
                el('span', 'zb-leg-item', el('i', 'zb-leg-dot'), 'Actual backtest'),
                el('span', 'zb-leg-item', el('i', 'zb-leg-dash'), 'Median simulation'),
                el('span', 'zb-leg-item', el('i', 'zb-leg-line'), 'Simulated runs'),
                el('span', 'zb-leg-item', el('i', 'zb-leg-sq'), '25–75% / 5–95% bands'),
            );
            (mcPathsLeg.children[0]!.children[0] as HTMLElement).style.background = 'var(--zj-profit)';
            (mcPathsLeg.children[1]!.children[0] as HTMLElement).style.color = 'var(--vela-fg-bright)';
            (mcPathsLeg.children[2]!.children[0] as HTMLElement).style.color = 'var(--zj-profit)';
            (mcPathsLeg.children[3]!.children[0] as HTMLElement).style.background = 'var(--vela-active)';

            const mcLiveTag = el('span', 'zb-live-tag', 'Live');
            mcLiveTag.hidden = true;
            const mcPathsCard = card(
                '',
                el('div', 'zb-card-head', el('div', 'zb-sweep-bar-group', el('span', 'zb-card-title', 'Simulated Net Profit Paths'), mcLiveTag, mcQuickWrap), mcPathStyleToggle.el),
                el('div', 'zb-chart-box zb-h-220', mcPathsChart.el),
                mcPinnedBar,
                mcPathsLeg,
            );

            const mcOutModeToggle = createToggleGroup({
                items: [
                    { value: 'hist', label: 'Histogram' },
                    { value: 'cum', label: 'Cumulative' },
                ],
                defaultValue: 'hist',
                size: 'sm',
                label: 'Outcome distribution mode',
                onValueChange: (v) => {
                    if (v === 'hist' || v === 'cum') {
                        mcOutMode = v;
                        renderMcDistributions();
                    }
                },
            });
            const mcDdModeToggle = createToggleGroup({
                items: [
                    { value: 'hist', label: 'Histogram' },
                    { value: 'cum', label: 'Cumulative' },
                ],
                defaultValue: 'hist',
                size: 'sm',
                label: 'Drawdown distribution mode',
                onValueChange: (v) => {
                    if (v === 'hist' || v === 'cum') {
                        mcDdMode = v;
                        renderMcDistributions();
                    }
                },
            });
            const mcOutChart = createMcDistChart(ctx.host, tip);
            const mcDdChart = createMcDistChart(ctx.host, tip);
            const mcDistsGrid = el(
                'div',
                'zb-grid-2',
                card('', el('div', 'zb-card-head', el('span', 'zb-card-title', 'Outcome Distribution'), mcOutModeToggle.el), el('div', 'zb-chart-box zb-h-185', mcOutChart.el)),
                card('', el('div', 'zb-card-head', el('span', 'zb-card-title', 'Open Max Drawdown Distribution'), mcDdModeToggle.el), el('div', 'zb-chart-box zb-h-185', mcDdChart.el)),
            );

            const mcStreaksBody = el('tbody');
            const mcStreaksCard = card(
                '',
                el('div', 'zb-card-title', 'Streaks & Recovery'),
                el('div', 'zb-table-wrap', el('table', 'zb-tbl', el('thead', '', el('tr', '', el('th', '', 'METRIC'), el('th', '', 'ACTUAL'), el('th', '', 'MEDIAN'), el('th', '', 'P95'))), mcStreaksBody)),
            );
            const simPage = el('div', 'zb-page', mcControls, mcKpiBar, mcPathsCard, mcDistsGrid, mcStreaksCard);

            // ── TAB 5: SWEEP RUNS (COMPACT TOOLBAR + COLLAPSIBLE FILTERS) ───────────────────────
            const sweepViewToggle = createToggleGroup({
                items: [
                    { value: 'all', label: 'All Runs' },
                    { value: 'best', label: 'Best / Symbol' },
                    { value: 'matrix', label: 'Matrix' },
                ],
                defaultValue: 'all',
                size: 'sm',
                label: 'Sweep view',
                onValueChange: (v) => {
                    if (v === 'all' || v === 'best' || v === 'matrix') {
                        sweepView = v;
                        renderSweepTab();
                    }
                },
            });
            const sweepMatchCount = el('span', 'zb-card-sub');
            const fRankSelect = el(
                'select',
                { className: 'zb-select', ariaLabel: 'Rank runs by' },
                ...RANKINGS.map((r) => el('option', { value: r.value, textContent: `Sort: ${r.label}` })),
            );
            fRankSelect.value = settings.rankBy;
            fRankSelect.addEventListener('change', () => {
                settings.rankBy = fRankSelect.value as RankBy;
                sweepFilter.rankBy = settings.rankBy;
                save();
                renderSweepTab();
            });
            const fLimitSelect = el(
                'select',
                { className: 'zb-select', ariaLabel: 'Show top runs' },
                el('option', { value: '25', textContent: 'Top 25' }),
                el('option', { value: '50', textContent: 'Top 50' }),
                el('option', { value: '100', textContent: 'Top 100' }),
                el('option', { value: '0', textContent: 'All' }),
            );
            fLimitSelect.value = '100';
            fLimitSelect.addEventListener('change', () => {
                sweepFilter.limit = Number(fLimitSelect.value) || Infinity;
                renderSweepTab();
            });

            const filterCountBadge = el('span', 'zb-badge-solid', '0');
            filterCountBadge.hidden = true;
            const filterToggleBtn = el('button', { type: 'button', className: 'zb-hbtn', ariaLabel: 'Toggle sweep filters' }, iconEl('desktop-filter'), el('span', '', 'Filters'), filterCountBadge, iconEl('chevron-down'));

            const activeFilterBar = el('div', 'zb-active-filters');
            activeFilterBar.hidden = true;

            const filterSymChips = el('div', 'zb-sweep-bar-group');
            const filterTfChips = el('div', 'zb-sweep-bar-group');
            const fMinTrades = el('input', { type: 'number', min: '0', placeholder: 'Min', className: 'zb-num', ariaLabel: 'Minimum trades' });
            const fMaxTrades = el('input', { type: 'number', min: '0', placeholder: 'Max', className: 'zb-num', ariaLabel: 'Maximum trades' });
            const fMinPf = el('input', { type: 'number', step: '0.1', min: '0', placeholder: '0.0', className: 'zb-num', ariaLabel: 'Minimum profit factor' });
            const fMinWr = el('input', { type: 'number', min: '0', max: '100', placeholder: '0', className: 'zb-num', ariaLabel: 'Minimum win rate percent' });
            const fMaxDd = el('input', { type: 'number', min: '0', placeholder: 'Any', className: 'zb-num', ariaLabel: 'Maximum drawdown USD' });
            const fProfitOnly = el('input', { type: 'checkbox' });
            const fResetBtn = el('button', { type: 'button', className: 'zb-link-btn', textContent: 'Reset' });
            const fHideBtn = el('button', { type: 'button', className: 'zb-muted-btn', textContent: 'Hide ↑' });

            const parseOptNum = (inp: HTMLInputElement): number | null => {
                const raw = inp.value.trim();
                if (!raw) return null;
                const n = Number(raw);
                return Number.isFinite(n) ? n : null;
            };
            const syncFilterInputs = () => {
                sweepFilter.minTrades = parseOptNum(fMinTrades);
                sweepFilter.maxTrades = parseOptNum(fMaxTrades);
                sweepFilter.minProfitFactor = parseOptNum(fMinPf);
                sweepFilter.minWinRatePct = parseOptNum(fMinWr);
                sweepFilter.maxDrawdown = parseOptNum(fMaxDd);
                sweepFilter.profitableOnly = fProfitOnly.checked;
                renderSweepTab();
            };
            for (const inp of [fMinTrades, fMaxTrades, fMinPf, fMinWr, fMaxDd]) inp.addEventListener('input', syncFilterInputs);
            fProfitOnly.addEventListener('change', syncFilterInputs);

            const resetSweepFilters = () => {
                sweepFilter.symbols = [];
                sweepFilter.timeframes = [];
                sweepFilter.minTrades = null;
                sweepFilter.maxTrades = null;
                sweepFilter.minProfitFactor = null;
                sweepFilter.minWinRatePct = null;
                sweepFilter.maxDrawdown = null;
                sweepFilter.profitableOnly = false;
                fMinTrades.value = '';
                fMaxTrades.value = '';
                fMinPf.value = '';
                fMinWr.value = '';
                fMaxDd.value = '';
                fProfitOnly.checked = false;
                renderSweepTab();
            };
            fResetBtn.addEventListener('click', resetSweepFilters);

            const filterDrawer = card(
                'zb-filter-drawer',
                el(
                    'div',
                    'zb-card-head',
                    el('div', 'zb-filter-row', el('span', '', 'Symbol'), filterSymChips, el('span', '', 'TF'), filterTfChips),
                    el('div', 'zb-sweep-bar-group', fResetBtn, fHideBtn),
                ),
                el(
                    'div',
                    'zb-filter-row zb-sep',
                    el('label', 'zb-filter-num', el('span', '', 'Trades'), fMinTrades, '–', fMaxTrades),
                    el('label', 'zb-filter-num', el('span', '', 'PF ≥'), fMinPf),
                    el('label', 'zb-filter-num', el('span', '', 'Win% ≥'), fMinWr),
                    el('label', 'zb-filter-num', el('span', '', 'Max DD ≤'), fMaxDd),
                    el('label', 'zb-filter-chk', fProfitOnly, el('span', '', 'Profitable only')),
                ),
            );
            filterDrawer.hidden = true;

            const setFiltersOpen = (open: boolean) => {
                filtersOpen = open;
                filterDrawer.hidden = !open;
                filterToggleBtn.setAttribute('aria-expanded', String(open));
                renderActiveFilterBar();
            };
            filterToggleBtn.addEventListener('click', () => setFiltersOpen(!filtersOpen));
            fHideBtn.addEventListener('click', () => setFiltersOpen(false));

            const sweepTableWrap = el('div', 'zb-table-wrap');
            const sweepTableCard = card('', sweepTableWrap);
            const sweepPage = el(
                'div',
                'zb-page',
                el(
                    'div',
                    'zb-sweep-bar',
                    el('div', 'zb-sweep-bar-group', sweepViewToggle.el, sweepMatchCount),
                    el('div', 'zb-sweep-bar-group', fRankSelect, fLimitSelect, filterToggleBtn),
                ),
                activeFilterBar,
                filterDrawer,
                sweepTableCard,
            );

            // ── Assemble tabs and root ──────────────────────────────────────────────────────────
            const empty = el('div', 'zb-empty');
            const pages: Record<Tab, HTMLElement> = {
                performance: perfPage,
                analysis: analysisPage,
                log: logPage,
                simulation: simPage,
                sweep: sweepPage,
            };
            const tabs = createTabs({
                items: [
                    { value: 'performance', label: 'Performance' },
                    { value: 'analysis', label: 'Trades Analysis' },
                    { value: 'log', label: 'Trades Log' },
                    { value: 'simulation', label: 'Simulation' },
                    { value: 'sweep', label: 'Sweep Runs' },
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
            const tabBar = el('div', 'zb-tabbar', tabs.el, activeRunPill);
            const rootEl = el('div', 'zj zb', topbar, setupDrawer, miniStatusBar, tabBar, perfPage, analysisPage, logPage, simPage, sweepPage, empty);
            body.append(rootEl);

            // ── Core helpers & state sync ───────────────────────────────────────────────────────
            const hasSweepRuns = (): boolean => (testContext?.totalTested ?? 0) > 1 || allRuns.length > 1;

            const showPage = () => {
                const has = busy || last !== null || allRuns.length > 0;
                const multi = hasSweepRuns();
                tabs.setHidden('sweep', !multi);
                if (!multi && settings.tab === 'sweep') {
                    settings.tab = 'performance';
                    tabs.setValue('performance');
                }
                empty.hidden = has;
                tabBar.hidden = !has;
                exportBtn.disabled = !last;
                mcLiveTag.hidden = !busy;
                for (const [value, page] of Object.entries(pages)) page.hidden = !has || value !== settings.tab;
                if (has) {
                    requestAnimationFrame(() => {
                        if (settings.tab === 'performance') {
                            equityChart.redraw();
                            dailyChart.redraw();
                            weekdayChart.redraw();
                        } else if (settings.tab === 'analysis') {
                            pnlHistChart.redraw();
                            winDonut.redraw();
                            scatterChart.redraw();
                        } else if (settings.tab === 'simulation') {
                            if (busy && liveSim) {
                                renderLiveSimulation(true);
                            } else if (!mcResult && last) {
                                recomputeMonteCarlo();
                            } else {
                                mcPathsChart.redraw();
                                mcOutChart.redraw();
                                mcDdChart.redraw();
                            }
                        }
                    });
                }
            };

            const setStatus = (text: string, kind: 'info' | 'busy' | 'warn' | 'error' = 'info') => {
                statusText.textContent = text;
                status.dataset.kind = kind;
                miniStatusText.textContent = text;
                miniStatus.dataset.kind = kind;
                syncMiniStatus();
            };

            const setEmpty = (title: string, text: string) => {
                empty.replaceChildren(el('b', '', title), text);
            };

            const strategies = () => scriptStore.list().filter((s) => isStrategy(s.source));
            const valuesOf = (id: string): { inputs: Values; props: Values } => settings.values[id] ?? { inputs: {}, props: {} };
            const current = () => (settings.strategy ? scriptStore.get(settings.strategy) : undefined);
            const targetSymbols = (): string[] => (settings.symbols.length ? settings.symbols : chart?.market.symbol ? [chart.market.symbol] : []);
            const targetTimeframes = (): string[] => (settings.timeframes.length ? settings.timeframes : chart?.market.timeframe ? [chart.market.timeframe] : []);
            const titleOf = (key: string): string => schema.inputs.find((i) => i.key === key)?.title || key;

            const sweepCfg = (): SweepConfig | undefined => {
                const id = settings.strategy;
                if (!id) return undefined;
                const cfg = (settings.sweep[id] ??= { on: false, ranges: {}, choices: {} });
                cfg.choices ??= {};
                return cfg;
            };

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

            const totalRunCount = (): number => targetSymbols().length * targetTimeframes().length * sweepCount(sweptAxes());

            const currentConfigKey = (): string => {
                const script = current();
                if (!script || !chart) return '';
                const { inputs, props: propValues } = valuesOf(script.id);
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
                            list.length ? 'Pick a strategy and click Run.' : 'Create a strategy in the Script panel first.',
                        );
                        showPage();
                    }
                    setStatus(list.length ? 'Pick a strategy.' : 'No strategies yet.');
                    return;
                }
                const total = totalRunCount();
                if (!last && !allRuns.length) {
                    setEmpty('Backtest a strategy', 'Pick a strategy and click Run.');
                    showPage();
                    setStatus(total > 1 ? `${count(total, 'run')} ready.` : 'Ready.', total > WARN_RUNS ? 'warn' : 'info');
                    return;
                }
                const key = currentConfigKey();
                if (testedKey && key !== testedKey) {
                    setStatus(total > WARN_RUNS ? `${count(total, 'run')} ready.` : 'Settings changed.', total > WARN_RUNS ? 'warn' : 'info');
                } else if (testedStatus.text) {
                    setStatus(testedStatus.text, testedStatus.kind);
                }
            };

            const range = (): { from: number; to: number } => {
                const now = Date.now();
                const preset = PRESETS.find((p) => p.value === settings.preset) ?? PRESETS[1];
                if (preset.months > 0) {
                    const from = new Date(now);
                    from.setMonth(from.getMonth() - preset.months);
                    return { from: from.getTime(), to: now };
                }
                if (preset.months === -1) {
                    const ytd = new Date(now);
                    ytd.setMonth(0, 1);
                    ytd.setHours(0, 0, 0, 0);
                    return { from: ytd.getTime(), to: now };
                }
                const from = settings.from ? parseLocalDay(settings.from, false) : now - 90 * DAY;
                const to = settings.to ? parseLocalDay(settings.to, true) : now;
                const validFrom = Number.isFinite(from) ? from : now - 90 * DAY;
                const validTo = Number.isFinite(to) ? to : now;
                return { from: Math.min(validFrom, validTo), to: Math.max(validFrom, validTo) };
            };

            const renderRange = () => {
                const r = range();
                for (const [val, btn] of presetBtns) btn.setAttribute('aria-pressed', String(val === settings.preset));
                fromInput.value = isoDay(r.from);
                toInput.value = isoDay(r.to);
                const days = Math.max(1, Math.round((r.to - r.from) / DAY));
                rangeSpanNote.textContent = `${days} ${days === 1 ? 'day' : 'days'}`;
                rangePill.textContent = `${shortDateNoYear(r.from)} – ${shortDate(r.to)}`;
            };

            // ── Popovers for Symbols & Timeframes ───────────────────────────────────────────────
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

            const renderMarket = () => {
                const syms = targetSymbols();
                const tfs = targetTimeframes();
                const chartSym = chart?.market.symbol ? displaySymbol(chart.market.symbol) : '';
                const chartTf = chart?.market.timeframe ? tfLabel(chart.market.timeframe) : '';

                const activeSym = activeRun ? displaySymbol(activeRun.symbol) : syms[0] ? displaySymbol(syms[0]) : '—';
                const activeTf = activeRun ? tfLabel(activeRun.timeframe) : tfs[0] ? tfLabel(tfs[0]) : '—';
                hdrSym.textContent = activeSym;
                hdrTf.textContent = activeTf;

                const multiMarket = syms.length > 1 || tfs.length > 1 || sweptAxes().length > 0;
                setupBadge.hidden = !multiMarket;
                setupBadge.textContent = `${syms.length}×${tfs.length}`;

                if (!settings.symbols.length) {
                    symbolsText.textContent = chartSym ? `Chart (${chartSym})` : 'Chart symbol';
                } else if (settings.symbols.length <= 2) {
                    symbolsText.textContent = settings.symbols.map(displaySymbol).join(', ');
                } else {
                    symbolsText.textContent = `${settings.symbols.length} symbols`;
                }

                if (!settings.timeframes.length) {
                    tfsText.textContent = chartTf ? `Chart (${chartTf})` : 'Chart TF';
                } else if (settings.timeframes.length <= 2) {
                    tfsText.textContent = settings.timeframes.map(tfLabel).join(', ');
                } else {
                    tfsText.textContent = `${settings.timeframes.length} TFs`;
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
                        settings.symbols = hasSymbol(sym) ? settings.symbols.filter((s) => displaySymbol(s).toUpperCase() !== norm) : [...settings.symbols, sym];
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
                        const matches = q ? candidates.filter((c) => c.ticker.toLowerCase().includes(q) || (c.description?.toLowerCase().includes(q) ?? false)) : candidates;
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
                                    settings.timeframes = on ? settings.timeframes.filter((x) => x !== tf) : [...settings.timeframes, tf].sort((a, b) => tfOrder(a) - tfOrder(b));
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
                stratMenu.setItems(
                    list.length
                        ? list.map((x) => ({ id: x.id, label: x.name || 'Untitled strategy', checked: x.id === settings.strategy }))
                        : [{ id: 'none', label: 'Write one in the Script panel: New strategy', disabled: true }],
                );
                propsLinkBtn.disabled = !s;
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

            const preferChart = () => {
                if (settings.strategy && scriptStore.get(settings.strategy)) return;
                const onChart = strategies().find((s) => chart && scriptOnChart(ctx as WidgetContext, s.id));
                settings.strategy = (onChart ?? strategies()[0])?.id;
            };

            const openProps = async () => {
                const s = current();
                if (!s) return;
                const inputs = schema.source === s.source ? schema.inputs : await runner.schema(s.source).catch(() => []);
                // shortcut: reads a literal `volume:` in strategy(); a computed one shows the 0.1 default, which the script's own still overrides until edited.
                const volume = Number(/\bstrategy\s*\([^)]*?\bvolume\s*:\s*([\d.]+)/.exec(s.source)?.[1] ?? 0.1);
                editStrategyValues(ctx.host, s.name || 'Strategy', { inputs, props: strategyPropSchema(volume) }, valuesOf(s.id), (next) => {
                    settings.values[s.id] = next;
                    save();
                    renderSweep();
                    syncStatus();
                });
            };

            // ── Sweep config inputs ─────────────────────────────────────────────────────────────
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
                const now = settings.strategy ? valuesOf(settings.strategy).inputs : {};
                const nextRenderKey = `${settings.strategy ?? ''}|${items.map((i) => `${i.key}:${i.type}:${i.title ?? ''}:${(i.options ?? []).join(',')}`).join('|')}`;
                if (!forceRebuild && sweepRenderedKey === nextRenderKey) {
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
                    return el(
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
                        ? 'No sweepable inputs.'
                        : ''
                    : !axes.length
                      ? ''
                      : count(total, 'run');
            };

            // ── Renderers for each tab ──────────────────────────────────────────────────────────
            const kpiItem = (lbl: string, val: string, sub = '', valCls = '') =>
                el('div', 'zb-kpi-item', el('div', 'zb-kpi-lbl', lbl), el('div', `zb-kpi-val ${valCls}`.trim(), val, ...(sub ? [el('span', 'zb-kpi-sub', sub)] : [])));

            const metricRow = (name: string, allVal: string, longVal: string, shortVal: string, allCls = '', longCls = '', shortCls = '') =>
                el('tr', '', el('td', 'zb-m', name), el('td', allCls, allVal), el('td', longCls, longVal), el('td', shortCls, shortVal));

            const renderEquityCurve = () => {
                if (!last) return;
                equityChart.setData(curveMode === 'equity' ? last.report.equity : last.report.drawdown, curveMode);
            };

            const renderPerformanceTab = () => {
                if (!last || !activeRun) return;
                const { report, props } = last;
                const a = report.analytics;
                const pAll = a.performance.all;
                const pLong = a.performance.long;
                const pShort = a.performance.short;
                const tAll = a.tradesAnalysis.all;

                renderEquityCurve();

                kpiBar.replaceChildren(
                    kpiItem('Net Profit', fmtUsd(pAll.netProfit, true), '', toneClass(pAll.netProfit)),
                    kpiItem('Trades', String(tAll.closed)),
                    kpiItem('Win Rate', tAll.winRate === null ? '—' : `${(tAll.winRate * 100).toFixed(2)}%`, `${tAll.wins} | ${tAll.losses}`),
                    kpiItem('Max Drawdown', fmtUsd(pAll.maxDrawdown), `${(pAll.maxDrawdownPct * 100).toFixed(2)}%`),
                    kpiItem('Profit Factor', ratio(pAll.profitFactor, 3), '', pAll.profitFactor === null ? '' : pAll.profitFactor >= 1 ? 'zj-profit' : 'zj-loss'),
                );

                dailyChart.setData(a.dailyPnl.map((d) => ({ label: d.label, value: d.net, sub: count(d.trades, 'trade') })));
                weekdayChart.setData(a.weekdayPnl.map((d) => ({ label: d.label, value: d.net, sub: count(d.trades, 'trade') })));

                perfTableBody.replaceChildren(
                    metricRow('Net Profit', fmtUsd(pAll.netProfit, true), fmtUsd(pLong.netProfit, true), fmtUsd(pShort.netProfit, true), toneClass(pAll.netProfit), toneClass(pLong.netProfit), toneClass(pShort.netProfit)),
                    metricRow('CAGR', fmtCagr(pAll.cagr), fmtCagr(pLong.cagr), fmtCagr(pShort.cagr)),
                    metricRow('Gross Profit', fmtUsd(pAll.grossProfit), fmtUsd(pLong.grossProfit), fmtUsd(pShort.grossProfit)),
                    metricRow('Gross Loss', fmtUsd(pAll.grossLoss), fmtUsd(pLong.grossLoss), fmtUsd(pShort.grossLoss)),
                    metricRow(
                        'Profit Factor',
                        ratio(pAll.profitFactor, 3),
                        ratio(pLong.profitFactor, 3),
                        ratio(pShort.profitFactor, 3),
                        pAll.profitFactor !== null ? (pAll.profitFactor >= 1 ? 'zj-profit' : 'zj-loss') : '',
                        pLong.profitFactor !== null ? (pLong.profitFactor >= 1 ? 'zj-profit' : 'zj-loss') : '',
                        pShort.profitFactor !== null ? (pShort.profitFactor >= 1 ? 'zj-profit' : 'zj-loss') : '',
                    ),
                    metricRow('Average P&L per Day', fmtUsd(pAll.avgPnlPerDay), fmtUsd(pLong.avgPnlPerDay), fmtUsd(pShort.avgPnlPerDay), toneClass(pAll.avgPnlPerDay), toneClass(pLong.avgPnlPerDay), toneClass(pShort.avgPnlPerDay)),
                    metricRow('Average P&L per Week', fmtUsd(pAll.avgPnlPerWeek), fmtUsd(pLong.avgPnlPerWeek), fmtUsd(pShort.avgPnlPerWeek), toneClass(pAll.avgPnlPerWeek), toneClass(pLong.avgPnlPerWeek), toneClass(pShort.avgPnlPerWeek)),
                    metricRow('Drawdown', `${fmtUsd(pAll.maxDrawdown)} (${(pAll.maxDrawdownPct * 100).toFixed(2)}%)`, '—', '—'),
                    el('tr', 'zb-subhead', el('td', { colSpan: 4 }, 'Risk-Adjusted Performance')),
                    metricRow('Calmar Ratio', pAll.calmar.toFixed(3), '—', '—', toneClass(pAll.calmar)),
                    metricRow('Sharpe Ratio', pAll.sharpe.toFixed(3), '—', '—', toneClass(pAll.sharpe)),
                    metricRow('Sortino Ratio', pAll.sortino.toFixed(3), '—', '—', toneClass(pAll.sortino)),
                );

                calendarCard.update(report.trades, activeRun.to);

                const row = (name: string, val: string) => el('div', 'zj-row', el('span', '', name), el('b', '', val));
                assumedRows.replaceChildren(
                    row('Market', `${displaySymbol(activeRun.symbol)} · ${tfLabel(activeRun.timeframe)}`),
                    ...sweptKeys.map((k) => row(titleOf(k), valueText(activeRun!.inputs[k]!))),
                    ...assumptions(props).map(([k, v]) => row(k, v)),
                    row('Total Commission', money(last.costs)),
                );
            };

            const renderAnalysisTab = () => {
                if (!last) return;
                const a = last.report.analytics;
                const tAll = a.tradesAnalysis.all;
                const tLong = a.tradesAnalysis.long;
                const tShort = a.tradesAnalysis.short;
                const dAll = a.duration.all;
                const dLong = a.duration.long;
                const dShort = a.duration.short;

                pnlHistChart.setData(a.pnlBins, a.pnlMarkers);
                winDonut.setData(tAll.wins, tAll.losses, tAll.breakeven);
                const dot = (bg: string) => {
                    const s = el('span', 'zb-leg-dot');
                    s.style.background = bg;
                    s.style.marginTop = '4px';
                    return s;
                };
                donutLegend.replaceChildren(
                    el('div', 'zb-donut-stat', dot('var(--zj-profit)'), el('div', '', el('b', '', String(tAll.wins)), el('small', '', 'winners'))),
                    el('div', 'zb-donut-stat', dot('var(--zj-loss)'), el('div', '', el('b', '', String(tAll.losses)), el('small', '', 'losers'))),
                    ...(tAll.breakeven ? [el('div', 'zb-donut-stat', dot('var(--vela-fg-muted)'), el('div', '', el('b', '', String(tAll.breakeven)), el('small', '', 'breakeven')))] : []),
                );

                const optUsd = (v: number | null) => (v === null ? '—' : fmtUsd(v));
                tradesAnalysisBody.replaceChildren(
                    metricRow('Closed Trades', String(tAll.closed), String(tLong.closed), String(tShort.closed)),
                    metricRow('Winning Trades', String(tAll.wins), String(tLong.wins), String(tShort.wins)),
                    metricRow('Losing Trades', String(tAll.losses), String(tLong.losses), String(tShort.losses)),
                    metricRow('Breakeven Trades', String(tAll.breakeven), String(tLong.breakeven), String(tShort.breakeven)),
                    metricRow('Win Rate', pct(tAll.winRate), pct(tLong.winRate), pct(tShort.winRate)),
                    metricRow('Avg P&L', optUsd(tAll.avgPnl), optUsd(tLong.avgPnl), optUsd(tShort.avgPnl), tAll.avgPnl !== null ? toneClass(tAll.avgPnl) : '', tLong.avgPnl !== null ? toneClass(tLong.avgPnl) : '', tShort.avgPnl !== null ? toneClass(tShort.avgPnl) : ''),
                    metricRow('Avg Winning Trade', optUsd(tAll.avgWin), optUsd(tLong.avgWin), optUsd(tShort.avgWin)),
                    metricRow('Avg Losing Trade', optUsd(tAll.avgLoss), optUsd(tLong.avgLoss), optUsd(tShort.avgLoss)),
                    metricRow('Largest Winning Trade', optUsd(tAll.largestWin), optUsd(tLong.largestWin), optUsd(tShort.largestWin)),
                    metricRow('Largest Losing Trade', optUsd(tAll.largestLoss), optUsd(tLong.largestLoss), optUsd(tShort.largestLoss)),
                );

                scatterChart.setData(a.tradeDetails);
                const f2 = (n: number) => Number(n.toFixed(2)).toString();
                durationBody.replaceChildren(
                    metricRow('Avg Trade Duration (bars)', f2(dAll.avgDurationBars), f2(dLong.avgDurationBars), f2(dShort.avgDurationBars)),
                    metricRow('Avg Winning Trade Duration (bars)', f2(dAll.avgWinDurationBars), f2(dLong.avgWinDurationBars), f2(dShort.avgWinDurationBars)),
                    metricRow('Avg Losing Trade Duration (bars)', f2(dAll.avgLossDurationBars), f2(dLong.avgLossDurationBars), f2(dShort.avgLossDurationBars)),
                    metricRow('Avg Trades per Day', f2(dAll.avgTradesPerDay), f2(dLong.avgTradesPerDay), f2(dShort.avgTradesPerDay)),
                    metricRow('Avg Trades per Week', f2(dAll.avgTradesPerWeek), f2(dLong.avgTradesPerWeek), f2(dShort.avgTradesPerWeek)),
                    metricRow('Longest Trade (bars)', String(dAll.longestTradeBars), String(dLong.longestTradeBars), String(dShort.longestTradeBars)),
                    metricRow('Shortest Trade (bars)', String(dAll.shortestTradeBars), String(dLong.shortestTradeBars), String(dShort.shortestTradeBars)),
                    metricRow('Longest Winning Streak (bars)', String(dAll.longestWinStreakBars), String(dLong.longestWinStreakBars), String(dShort.longestWinStreakBars)),
                    metricRow('Longest Losing Streak (bars)', String(dAll.longestLossStreakBars), String(dLong.longestLossStreakBars), String(dShort.longestLossStreakBars)),
                );
            };

            const revealTrade = (t: TradeDetailRow) => {
                if (!chart || !activeRun) return;
                const chartSym = displaySymbol(chart.market.symbol ?? '').toUpperCase();
                if (chartSym && displaySymbol(activeRun.symbol).toUpperCase() !== chartSym) return;
                const bar = timeframeToMs(chart.market.timeframe ?? '60') || 60_000;
                const pad = Math.max(30 * bar, (t.closedAt - t.openedAt) / 2);
                chart.setVisibleRange({ from: t.openedAt - pad, to: t.closedAt + pad });
            };

            const renderTradesLog = () => {
                const all = last?.report.analytics.tradeDetails ?? [];
                const cols: Array<{ id: typeof logSortCol | null; label: string; left?: boolean }> = [
                    { id: 'num', label: 'Trade #', left: true },
                    { id: 'openedAt', label: 'Entry', left: true },
                    { id: null, label: 'Exit', left: true },
                    { id: null, label: 'Size' },
                    { id: 'net', label: 'Net P&L' },
                    { id: 'mfe', label: 'MFE' },
                    { id: 'mae', label: 'MAE' },
                    { id: 'cumNet', label: 'Cumulative P&L' },
                ];
                logHeadRow.replaceChildren(
                    ...cols.map((c) => {
                        const arrow = c.id && c.id === logSortCol ? (logSortDir === 'desc' ? ' ↓' : ' ↑') : '';
                        const th = el('th', `${c.left ? 'zb-left' : ''} ${c.id ? 'zb-sort' : ''}`.trim(), `${c.label}${arrow}`);
                        if (c.id) {
                            const colId = c.id;
                            th.addEventListener('click', () => {
                                if (logSortCol === colId) logSortDir = logSortDir === 'desc' ? 'asc' : 'desc';
                                else {
                                    logSortCol = colId;
                                    logSortDir = 'desc';
                                }
                                renderTradesLog();
                            });
                        }
                        return th;
                    }),
                );

                const filtered = all.filter((t) => {
                    if (logSide !== 'all' && t.side !== logSide) return false;
                    if (logOutcome === 'win' && t.net <= 0) return false;
                    if (logOutcome === 'loss' && t.net >= 0) return false;
                    return true;
                });
                const dir = logSortDir === 'desc' ? -1 : 1;
                filtered.sort((a, b) => (a[logSortCol] - b[logSortCol]) * dir);

                if (!filtered.length) {
                    logBody.replaceChildren(el('tr', '', el('td', { colSpan: 8, className: 'zb-empty-cell' }, 'No matching closed trades.')));
                    return;
                }
                const compact = logView === 'compact';
                logBody.replaceChildren(
                    ...filtered.map((t) => {
                        const entryCell = compact
                            ? el('td', 'zb-left', el('span', 'zb-trade-dt', `${fmtTradeTime(t.openedAt, true)} · `), el('span', 'zb-trade-px', price(t.entry)))
                            : el('td', 'zb-left', el('div', 'zb-trade-dt', fmtTradeTime(t.openedAt)), el('div', 'zb-trade-px', price(t.entry)));
                        const exitCell = compact
                            ? el('td', 'zb-left', el('span', 'zb-trade-dt', `${fmtTradeTime(t.closedAt, true)} · `), el('span', 'zb-trade-px', price(t.exit)))
                            : el(
                                  'td',
                                  'zb-left',
                                  el('div', 'zb-trade-dt', fmtTradeTime(t.closedAt), ...(t.reason ? [el('span', 'zb-reason', t.reason.toUpperCase())] : [])),
                                  el('div', 'zb-trade-px', price(t.exit)),
                              );
                        const tr = el(
                            'tr',
                            'zb-click',
                            el('td', 'zb-left', String(t.num), el('span', `zb-side-pill ${t.side === 'long' ? 'zb-side-long' : 'zb-side-short'}`, t.side)),
                            entryCell,
                            exitCell,
                            el('td', '', price(t.volume)),
                            el('td', toneClass(t.net), fmtUsd(t.net, true)),
                            el('td', '', fmtUsd(t.mfe)),
                            el('td', 'zb-m', fmtUsd(t.mae)),
                            el('td', '', fmtUsd(t.cumNet, true)),
                        );
                        tr.addEventListener('click', () => revealTrade(t));
                        return tr;
                    }),
                );
            };

            // ── Simulation (Monte Carlo) renderers ──────────────────────────────────────────────
            const renderMcPinnedBar = (path: SimulatedPathSummary | null) => {
                const sim = mcResult;
                const total = sim?.sampledPaths.length ?? 0;
                const qMap: Record<'best' | 'p95' | 'p5' | 'worst', number> = {
                    worst: 0,
                    p5: total ? Math.round(0.05 * (total - 1)) : -1,
                    p95: total ? Math.round(0.95 * (total - 1)) : -1,
                    best: total - 1,
                };
                for (const [k, btn] of mcQuickBtns) btn.setAttribute('aria-pressed', String(mcPinnedIdx >= 0 && qMap[k] === mcPinnedIdx));

                if (!path) {
                    mcPinnedBar.hidden = true;
                    return;
                }
                mcPinnedBar.hidden = false;
                const unpin = el('button', { type: 'button', className: 'zb-muted-btn', textContent: 'Clear ×' });
                unpin.addEventListener('click', () => {
                    mcPinnedIdx = -1;
                    mcPathsChart.setPinned(-1);
                    renderMcPinnedBar(null);
                });
                const dot = el('i', 'zb-leg-dot');
                dot.style.background = 'var(--vela-warning, #ff9800)';
                mcPinnedBar.replaceChildren(
                    el(
                        'div',
                        'zb-mc-pinned-items',
                        el('span', 'zb-leg-item', dot, el('strong', '', `Sim #${path.runNo}`), el('span', 'zb-badge-pill', `${path.tag} · #${path.rankFromTop}/${path.totalRuns}`)),
                        el('span', '', 'Final P&L: ', el('strong', toneClass(path.finalNet), fmtUsd(path.finalNet, true))),
                        el('span', '', 'Peak: ', el('strong', '', fmtUsd(path.peak, true))),
                        el('span', '', 'Max DD: ', el('strong', 'zj-loss', `−${fmtUsd(path.maxDd)}`)),
                        el('span', '', 'Win Rate: ', el('strong', '', `${path.winRate.toFixed(1)}%`)),
                        el('span', '', 'Max Loss Streak: ', el('strong', '', `${path.maxLossStreak} trades`)),
                    ),
                    unpin,
                );
            };

            const pickQuickMcPath = (key: 'best' | 'p95' | 'p5' | 'worst') => {
                if (!mcResult || !mcResult.sampledPaths.length) return;
                const len = mcResult.sampledPaths.length;
                const target = key === 'worst' ? 0 : key === 'best' ? len - 1 : key === 'p5' ? Math.round(0.05 * (len - 1)) : Math.round(0.95 * (len - 1));
                mcPinnedIdx = mcPinnedIdx === target ? -1 : target;
                if (mcPathStyle === 'bands' && mcPinnedIdx >= 0) {
                    mcPathStyle = 'both';
                    mcPathStyleToggle.setValue('both');
                    mcPathsChart.setStyle('both');
                }
                mcPathsChart.setPinned(mcPinnedIdx);
                renderMcPinnedBar(mcPinnedIdx >= 0 ? mcResult.sampledPaths[mcPinnedIdx] ?? null : null);
            };

            const renderMcDistributions = () => {
                if (!mcResult) return;
                const cap = last?.props.capital ?? liveCapital;
                mcOutChart.setData(mcResult.outcomeDist, mcOutMode, 'outcome', mcUnit, cap);
                mcDdChart.setData(mcResult.drawdownDist, mcDdMode, 'drawdown', mcUnit, cap);
            };

            const renderMonteCarlo = () => {
                if (!mcResult) return;
                const r = mcResult;
                const isPct = mcUnit === 'pct';
                const fmtDd = (usd: number, pctVal: number) => (isPct ? `${pctVal.toFixed(2)}%` : fmtUsd(usd));

                mcKpiBar.replaceChildren(
                    kpiItem('Probability of Profit', r.runs ? `${r.probOfProfit.toFixed(1)}%` : '—', '', r.runs ? (r.probOfProfit >= 50 ? 'zj-profit' : 'zj-loss') : ''),
                    kpiItem('Median Outcome', r.runs ? (isPct ? `${r.medianOutcomePct >= 0 ? '+' : ''}${r.medianOutcomePct.toFixed(2)}%` : fmtUsd(r.medianOutcome)) : '—', '', r.runs ? toneClass(r.medianOutcome) : ''),
                    kpiItem('P95–P99 Drawdown', r.runs ? `${fmtDd(r.p95Drawdown, r.p95DrawdownPct)} – ${fmtDd(r.p99Drawdown, r.p99DrawdownPct)}` : '—'),
                    kpiItem('Risk of Ruin', r.runs ? `${r.riskOfRuin.toFixed(1)}%` : '—', '', r.runs ? (r.riskOfRuin > 0 ? 'zj-loss' : 'zj-profit') : ''),
                    kpiItem(`P(DD ≥ ${r.ddMultiplier}×)`, r.runs ? `${r.probDrawdownExceeds.toFixed(1)}%` : '—', '', r.runs && r.probDrawdownExceeds > 10 ? 'zj-loss' : ''),
                    kpiItem('P95 Max Losing Streak', r.runs ? `${r.p95MaxLossStreak} trades` : '—'),
                    kpiItem('Actual Open Max DD', r.runs ? fmtDd(r.actualOpenMaxDd, r.actualOpenMaxDdPct) : '—'),
                );

                mcPathsChart.setData(r, mcPathStyle, mcPinnedIdx);
                renderMcPinnedBar(mcPinnedIdx >= 0 ? r.sampledPaths[mcPinnedIdx] ?? null : null);
                renderMcDistributions();

                const sRow = (name: string, m: { actual: number; median: number; p95: number }) =>
                    el('tr', '', el('td', 'zb-m', name), el('td', '', count(m.actual, 'trade')), el('td', '', count(m.median, 'trade')), el('td', '', count(m.p95, 'trade')));
                mcStreaksBody.replaceChildren(
                    sRow('Longest losing streak', r.streaks.longestLossStreak),
                    sRow('Max DD duration', r.streaks.maxDdDuration),
                    sRow('Recovery duration', r.streaks.recoveryDuration),
                );
            };

            const renderLiveSimulation = (force = false) => {
                if (!liveSim) return;
                if (!force && !liveSim.dirty) return;
                mcResult = liveSim.snapshot(liveCapital, mcMult);
                if (mcPinnedIdx >= mcResult.sampledPaths.length) mcPinnedIdx = -1;
                renderMonteCarlo();
            };

            const recomputeMonteCarlo = () => {
                if (busy && liveSim) {
                    renderLiveSimulation(true);
                    return;
                }
                if (!last) {
                    mcResult = null;
                    return;
                }
                mcResult = runMonteCarlo(last.report.analytics.tradeDetails, {
                    capital: last.props.capital,
                    method: mcMethod,
                    runs: 1000,
                    ddMultiplier: mcMult,
                    samplePaths: 40,
                });
                if (mcPinnedIdx >= mcResult.sampledPaths.length) mcPinnedIdx = -1;
                renderMonteCarlo();
            };

            // ── Sweep Runs Tab (Collapsible filters + All / Best per Symbol / Matrix) ───────────
            const renderActiveFilterBar = () => {
                const items: Array<{ label: string; clear: () => void }> = [];
                if (sweepFilter.symbols.length) items.push({ label: `Symbol: ${sweepFilter.symbols.map(displaySymbol).join(', ')}`, clear: () => (sweepFilter.symbols = []) });
                if (sweepFilter.timeframes.length) items.push({ label: `TF: ${sweepFilter.timeframes.map(tfLabel).join(', ')}`, clear: () => (sweepFilter.timeframes = []) });
                if (sweepFilter.minTrades !== null) items.push({ label: `Trades ≥ ${sweepFilter.minTrades}`, clear: () => { sweepFilter.minTrades = null; fMinTrades.value = ''; } });
                if (sweepFilter.maxTrades !== null) items.push({ label: `Trades ≤ ${sweepFilter.maxTrades}`, clear: () => { sweepFilter.maxTrades = null; fMaxTrades.value = ''; } });
                if (sweepFilter.minProfitFactor !== null) items.push({ label: `PF ≥ ${sweepFilter.minProfitFactor}`, clear: () => { sweepFilter.minProfitFactor = null; fMinPf.value = ''; } });
                if (sweepFilter.minWinRatePct !== null) items.push({ label: `Win% ≥ ${sweepFilter.minWinRatePct}%`, clear: () => { sweepFilter.minWinRatePct = null; fMinWr.value = ''; } });
                if (sweepFilter.maxDrawdown !== null) items.push({ label: `Max DD ≤ ${money(sweepFilter.maxDrawdown)}`, clear: () => { sweepFilter.maxDrawdown = null; fMaxDd.value = ''; } });
                if (sweepFilter.profitableOnly) items.push({ label: 'Profitable only', clear: () => { sweepFilter.profitableOnly = false; fProfitOnly.checked = false; } });

                const n = countActiveFilters(sweepFilter);
                filterCountBadge.textContent = String(n);
                filterCountBadge.hidden = n === 0;
                filterToggleBtn.dataset.active = String(filtersOpen || n > 0);

                if (filtersOpen || !items.length) {
                    activeFilterBar.hidden = true;
                    return;
                }
                activeFilterBar.hidden = false;
                const clearAll = el('button', { type: 'button', className: 'zb-muted-btn', textContent: 'Clear all' });
                clearAll.addEventListener('click', resetSweepFilters);
                activeFilterBar.replaceChildren(
                    ...items.map((it) => {
                        const pill = el('button', { type: 'button', className: 'zb-af-pill' }, it.label, ' ×');
                        pill.addEventListener('click', () => {
                            it.clear();
                            renderSweepTab();
                        });
                        return pill;
                    }),
                    clearAll,
                );
            };

            const renderSweepTab = () => {
                renderActiveFilterBar();
                const uniqueSyms = [...new Set(allRuns.map((r) => r.symbol))];
                const uniqueTfs = [...new Set(allRuns.map((r) => r.timeframe))];

                // Symbol & TF filter chips
                const makeChip = (text: string, pressed: boolean, onClick: () => void) => {
                    const b = el('button', { type: 'button', className: 'zb-chip', textContent: text });
                    b.setAttribute('aria-pressed', String(pressed));
                    b.addEventListener('click', onClick);
                    return b;
                };
                filterSymChips.replaceChildren(
                    makeChip('All', sweepFilter.symbols.length === 0, () => {
                        sweepFilter.symbols = [];
                        renderSweepTab();
                    }),
                    ...uniqueSyms.map((sym) =>
                        makeChip(displaySymbol(sym), sweepFilter.symbols.includes(sym), () => {
                            sweepFilter.symbols = sweepFilter.symbols.includes(sym) ? sweepFilter.symbols.filter((x) => x !== sym) : [...sweepFilter.symbols, sym];
                            renderSweepTab();
                        }),
                    ),
                );
                filterTfChips.replaceChildren(
                    makeChip('All', sweepFilter.timeframes.length === 0, () => {
                        sweepFilter.timeframes = [];
                        renderSweepTab();
                    }),
                    ...uniqueTfs.map((tf) =>
                        makeChip(tfLabel(tf), sweepFilter.timeframes.includes(tf), () => {
                            sweepFilter.timeframes = sweepFilter.timeframes.includes(tf) ? sweepFilter.timeframes.filter((x) => x !== tf) : [...sweepFilter.timeframes, tf];
                            renderSweepTab();
                        }),
                    ),
                );

                const { matched, visible } = filterAndRankSweepRuns(allRuns, sweepFilter);

                if (sweepView === 'matrix') {
                    sweepMatchCount.textContent = `${matched.length} matching ${matched.length === 1 ? 'run' : 'runs'}`;
                    const syms = sweepFilter.symbols.length ? sweepFilter.symbols : uniqueSyms;
                    const tfs = sweepFilter.timeframes.length ? sweepFilter.timeframes : uniqueTfs;
                    const matrix = buildSymbolTimeframeMatrix(matched, syms, tfs);
                    const headRow = el('tr', '', el('th', '', 'Symbol'), ...tfs.map((tf) => el('th', '', tfLabel(tf))));
                    const rows = syms.map((sym) =>
                        el(
                            'tr',
                            '',
                            el('td', '', el('strong', '', displaySymbol(sym))),
                            ...tfs.map((tf) => {
                                const best = matrix.get(`${sym.toUpperCase()}|${tf}`);
                                if (!best) return el('td', 'zb-m', '—');
                                const btn = el(
                                    'button',
                                    { type: 'button', className: 'zb-matrix-btn' },
                                    el('div', '', el('strong', '', signed(best.figures.net))),
                                    el('div', 'zb-matrix-sub', `PF ${ratio(best.figures.profitFactor)} · ${best.figures.trades}T`),
                                );
                                btn.dataset.tone = best.figures.net >= 0 ? 'profit' : 'loss';
                                btn.addEventListener('click', () => selectMarketRun(best));
                                return el('td', '', btn);
                            }),
                        ),
                    );
                    sweepTableWrap.replaceChildren(el('table', 'zb-tbl', el('thead', '', headRow), el('tbody', '', ...rows)));
                    return;
                }

                const list = sweepView === 'best' ? bestPerSymbol(matched) : visible;
                sweepMatchCount.textContent = `${list.length} / ${matched.length} runs`;
                const headRow = el(
                    'tr',
                    '',
                    el('th', '', '#'),
                    el('th', 'zb-left', 'Symbol'),
                    el('th', '', 'TF'),
                    ...sweptKeys.map((k) => el('th', '', titleOf(k))),
                    el('th', '', 'Net P&L'),
                    el('th', '', 'PF'),
                    el('th', '', 'Win Rate'),
                    el('th', '', 'Max DD'),
                    el('th', '', 'Trades'),
                );
                if (!list.length) {
                    sweepTableWrap.replaceChildren(
                        el('table', 'zb-tbl', el('thead', '', headRow), el('tbody', '', el('tr', '', el('td', { colSpan: 8 + sweptKeys.length, className: 'zb-empty-cell' }, 'No runs match the current filters.')))),
                    );
                    return;
                }
                const bodyRows = list.map((r, idx) => {
                    const f = r.figures;
                    const tr = el(
                        'tr',
                        'zb-click',
                        el('td', 'zb-m', String(idx + 1)),
                        el('td', 'zb-left', el('strong', '', displaySymbol(r.symbol))),
                        el('td', '', el('span', 'zb-tf-badge', tfLabel(r.timeframe))),
                        ...sweptKeys.map((k) => el('td', '', valueText(r.inputs[k]!))),
                        el('td', toneClass(f.net), signed(f.net)),
                        el('td', f.profitFactor !== null ? (f.profitFactor >= 1 ? 'zj-profit' : 'zj-loss') : '', ratio(f.profitFactor)),
                        el('td', '', pct(f.winRate)),
                        el('td', f.maxDrawdown > 0 ? 'zj-loss' : '', f.maxDrawdown ? `−${money(f.maxDrawdown)}` : money(0)),
                        el('td', '', String(f.trades)),
                    );
                    if (activeRun && r.cacheKey === activeRun.cacheKey) tr.dataset.selected = 'true';
                    tr.addEventListener('click', () => selectMarketRun(r));
                    return tr;
                });
                sweepTableWrap.replaceChildren(el('table', 'zb-tbl', el('thead', '', headRow), el('tbody', '', ...bodyRows)));
            };

            // ── Run selection, caching & worker execution ───────────────────────────────────────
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

            const applyDetail = (r: MarketRun, detail: BacktestRunDetail, props: StrategyProps) => {
                activeRun = r;
                last = { ...detail, props, symbol: r.symbol, timeframe: r.timeframe };
                mcResult = null;
                mcPinnedIdx = -1;

                hdrSym.textContent = displaySymbol(r.symbol);
                hdrTf.textContent = tfLabel(r.timeframe);
                const paramSummary = sweptKeys.map((k) => `${titleOf(k)} ${valueText(r.inputs[k]!)}`).join(' · ');
                activeRunPill.replaceChildren(
                    'Viewing: ',
                    el('strong', '', `${displaySymbol(r.symbol)} ${tfLabel(r.timeframe)}`),
                    ...(paramSummary ? [` (${paramSummary})`] : []),
                );

                tabs.setCount('log', detail.report.stats.trades || null);
                tabs.setCount('sweep', hasSweepRuns() ? (testContext?.totalTested ?? allRuns.length) : null);
                renderPerformanceTab();
                renderAnalysisTab();
                renderTradesLog();
                if (settings.tab === 'simulation') recomputeMonteCarlo();
                if (hasSweepRuns()) renderSweepTab();
                showPage();
            };

            const selectMarketRun = (r: MarketRun) => {
                const tc = testContext;
                if (!tc) return;
                const cached = bestDetails.get(r.cacheKey) ?? detailCache.get(r.cacheKey);
                if (cached) {
                    applyDetail(r, cached, tc.props);
                    return;
                }
                if (busy) return;
                const reqId = (detailId += 1);
                setStatus(`Loading ${displaySymbol(r.symbol)} ${tfLabel(r.timeframe)}…`, 'busy');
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

            // ── Export Handler (HTML / XLSX / XML) ──────────────────────────────────────────────
            const runExport = (format: 'html' | 'xlsx' | 'xml') => {
                if (!last || !activeRun) return;
                const script = current();
                const { matched } = hasSweepRuns() ? filterAndRankSweepRuns(allRuns, sweepFilter) : { matched: [] };
                const payload: BacktestExportPayload = {
                    strategyName: script?.name || 'Strategy',
                    symbol: displaySymbol(activeRun.symbol),
                    timeframe: tfLabel(activeRun.timeframe),
                    from: activeRun.first,
                    to: activeRun.to,
                    report: last.report,
                    props: last.props,
                    costs: last.costs,
                    inputs: activeRun.inputs,
                    sweptKeys,
                    sweepRuns: matched.map((r) => ({ symbol: displaySymbol(r.symbol), timeframe: tfLabel(r.timeframe), inputs: r.inputs, figures: r.figures })),
                };
                const filename = exportFilename(payload, format);
                if (format === 'html') {
                    downloadExport(filename, exportBacktestHtml(payload), 'text/html;charset=utf-8');
                } else if (format === 'xml') {
                    downloadExport(filename, exportBacktestXml(payload), 'application/xml;charset=utf-8');
                } else {
                    downloadExport(filename, exportBacktestXlsx(payload), 'application/vnd.openxmlformats-officedocument.spreadsheetml.sheet');
                }
                setStatus(`Exported ${filename}`, 'info');
            };

            const stopLiveTimers = () => {
                if (phraseTimer !== null) {
                    clearInterval(phraseTimer);
                    phraseTimer = null;
                }
                if (liveRefreshTimer !== null) {
                    clearInterval(liveRefreshTimer);
                    liveRefreshTimer = null;
                }
            };

            const setLivePhase = (phase: 'loading' | 'running') => {
                if (livePhase === phase && status.dataset.kind === 'busy') return;
                livePhase = phase;
                phraseIndex = 0;
                const list = phase === 'loading' ? LOADING_PHRASES : RUNNING_PHRASES;
                setStatus(list[0]!, 'busy');
            };

            const startLiveTimers = () => {
                stopLiveTimers();
                phraseIndex = 0;
                setStatus(LOADING_PHRASES[0]!, 'busy');
                phraseTimer = setInterval(() => {
                    if (!busy) return;
                    const list = livePhase === 'loading' ? LOADING_PHRASES : RUNNING_PHRASES;
                    phraseIndex = (phraseIndex + 1) % list.length;
                    setStatus(list[phraseIndex]!, 'busy');
                }, STATUS_PHRASE_MS);
                liveRefreshTimer = setInterval(() => {
                    if (!busy || !liveSim) return;
                    renderLiveSimulation(false);
                }, LIVE_REFRESH_MS);
            };

            const stopRun = () => {
                runId += 1;
                detailId += 1;
                stopLiveTimers();
                runner.cancel();
                busy = false;
                liveSim = null;
                renderAction();
                setStatus('Stopped.');
                showPage();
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
                livePhase = 'loading';
                liveSim = createLiveSimulation();
                liveCapital = last?.props.capital ?? 100_000;
                mcPinnedIdx = -1;
                renderAction();

                // Collapse Setup and open Simulation immediately so charts stream in live every 0.5s.
                setSetupOpen(false);
                settings.tab = 'simulation';
                tabs.setValue('simulation');
                save();
                startLiveTimers();
                renderLiveSimulation(true);
                showPage();

                try {
                    if (schema.source !== script.source) {
                        const inputsSchema = await runner.schema(script.source);
                        if (!fresh()) return;
                        schema = { source: script.source, inputs: inputsSchema };
                        renderSweep(true);
                    }
                    const axes = sweptAxes();
                    const totalMarkets = syms.length * tfs.length;

                    const { from, to } = range();
                    const { inputs, props: propValues } = valuesOf(script.id);
                    const configKey = currentConfigKey();
                    const base = { ...Object.fromEntries(schema.inputs.map((i) => [i.key, i.defval])), ...inputs };

                    const nextAllRuns: MarketRun[] = [];
                    const nextBestDetails = new Map<string, BacktestRunDetail>();
                    let resolvedProps: StrategyProps | null = null;
                    let totalTested = 0;
                    let firstErr: string | undefined;

                    for (const symbol of syms) {
                        const symLabel = displaySymbol(symbol);
                        let spec: PaperSpec | undefined;

                        for (const tf of tfs) {
                            try {
                                const barsKey = `${symbol}|${tf}|${isoDay(from)}|${isoDay(to)}`;
                                if (!barsCache.has(barsKey) || Date.now() - barsCache.get(barsKey)!.at > BARS_FRESH_MS) {
                                    setLivePhase('loading');
                                }
                                const loaded = await loadBarsFor(symbol, tf, from, to);
                                if (!fresh()) return;
                                const traded = loaded.filter((b) => b.time >= from).length;
                                if (!traded) throw new Error(`No ${symLabel} bars between ${shortDate(from)} and ${shortDate(to)}.`);

                                spec ??= (await specOf?.(symbol).catch(() => undefined)) ?? fallbackSpec(symLabel, loaded);
                                if (!fresh()) return;

                                setLivePhase('running');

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
                                    (_doneCount, _totalCount, _workers, batch) => {
                                        if (!fresh() || !batch || !liveSim) return;
                                        liveSim.add(batch);
                                    },
                                );
                                if (!fresh()) return;

                                totalTested += res.totalTested;
                                resolvedProps = res.props;
                                liveCapital = res.props.capital;
                                if (schema.source !== script.source || schema.inputs.length !== res.inputsSchema.length) {
                                    schema = { source: script.source, inputs: res.inputsSchema };
                                    renderSweep();
                                }

                                // Single-combo markets skip progress batches; feed their outcome and curve into the live Simulation directly.
                                if (res.totalTested === 1 && res.runs[0] && liveSim) {
                                    const f = res.runs[0].figures;
                                    const eqPts = res.detail?.report.equity.map((pt) => pt.y) ?? [];
                                    liveSim.add({
                                        outcomes: [{ net: f.net, maxDrawdown: f.maxDrawdown, trades: f.trades, winRate: f.winRate }],
                                        ...(eqPts.length
                                            ? {
                                                  curves: [
                                                      {
                                                          net: f.net,
                                                          maxDrawdown: f.maxDrawdown,
                                                          winRate: (f.winRate ?? 0) * 100,
                                                          points: resampleNetCurve(eqPts, 0, LIVE_CURVE_STEPS),
                                                          maxLossStreak: res.detail?.report.stats.longestLossStreak ?? 0,
                                                      },
                                                  ],
                                              }
                                            : {}),
                                    });
                                }

                                const first = Math.max(from, loaded[0]!.time);
                                const tfRuns: MarketRun[] = res.runs.map((r) => ({
                                    ...r,
                                    symbol,
                                    timeframe: tf,
                                    cacheKey: `${symbol}|${tf}|${r.index}`,
                                    barsKey,
                                    from,
                                    to,
                                    first,
                                    traded,
                                    spec: spec!,
                                }));
                                nextAllRuns.push(...retainTopRuns(tfRuns, (r) => r.figures, TOP_K_PER_METRIC));
                                if (res.detail) {
                                    const { index, ...detail } = res.detail;
                                    nextBestDetails.set(`${symbol}|${tf}|${index}`, detail);
                                }
                            } catch (err) {
                                if (!fresh() || err instanceof BacktestCancelledError) return;
                                if (totalMarkets === 1) throw err;
                                firstErr ??= err instanceof Error ? err.message : String(err);
                            }
                        }
                    }

                    if (!fresh()) return;
                    if (!resolvedProps || !nextAllRuns.length) throw new Error(firstErr ?? 'No backtest runs completed.');

                    bestDetails.clear();
                    for (const [k, v] of nextBestDetails) bestDetails.set(k, v);
                    detailCache.clear();
                    const settingsNote = Object.keys(inputs).length || Object.keys(propValues).length ? '' : ' · default inputs';
                    testContext = { source: script.source, propValues, props: resolvedProps, settingsNote, symbols: [...syms], timeframes: [...tfs], totalTested };
                    testedKey = configKey;
                    sweptKeys = axes.map((x) => x.key);
                    allRuns = rankRuns(nextAllRuns, (r) => r.figures, settings.rankBy);

                    sweepFilter.symbols = sweepFilter.symbols.filter((s) => syms.includes(s));
                    sweepFilter.timeframes = sweepFilter.timeframes.filter((t) => tfs.includes(t));
                    sweepFilter.rankBy = settings.rankBy;
                    fRankSelect.value = settings.rankBy;

                    const winner = allRuns[0]!;
                    const winnerDetail = bestDetails.get(winner.cacheKey);
                    const refused = winnerDetail?.refused.length ? ` · ${count(winnerDetail.refused.length, 'order')} refused` : '';
                    const clock = new Date().toLocaleTimeString('en-GB', { hour: '2-digit', minute: '2-digit' });
                    testedStatus = {
                        text: `Done${totalTested > 1 ? ` · ${count(totalTested, 'run')}` : ''} · ${clock}${refused}`,
                        kind: refused ? 'error' : 'info',
                    };

                    stopLiveTimers();
                    busy = false;
                    liveSim = null;
                    setStatus(testedStatus.text, testedStatus.kind);
                    selectMarketRun(winner);
                } catch (err) {
                    if (fresh() && !(err instanceof BacktestCancelledError)) {
                        setStatus(err instanceof Error ? err.message : String(err), 'error');
                    }
                } finally {
                    if (fresh()) {
                        stopLiveTimers();
                        busy = false;
                        liveSim = null;
                        renderAction();
                        loadSchema();
                        syncMiniStatus();
                        showPage();
                    }
                }
            };

            const watch = (next: Vela) => {
                const offMarket = next.on('market:changed', () => {
                    renderMarket();
                    syncStatus();
                });
                return offMarket;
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
            setSetupOpen(true);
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
                    showPage();
                },
                destroy() {
                    runId += 1;
                    detailId += 1;
                    stopLiveTimers();
                    liveSim = null;
                    runner.destroy();
                    barsCache.clear();
                    allRuns = [];
                    activeRun = null;
                    last = null;
                    testContext = null;
                    bestDetails.clear();
                    detailCache.clear();
                    openPop?.hide();
                    openPop = null;
                    offChart();
                    offBacktest();
                    offStore();
                    stratMenu.destroy();
                    exportMenu.destroy();
                    sweepSwitch.destroy();
                    runBtn.destroy();
                    stopBtn.destroy();
                    curveToggle.destroy();
                    logSideToggle.destroy();
                    logOutcomeToggle.destroy();
                    logViewToggle.destroy();
                    mcMethodToggle.destroy();
                    mcDdToggle.destroy();
                    mcUnitToggle.destroy();
                    mcPathStyleToggle.destroy();
                    mcOutModeToggle.destroy();
                    mcDdModeToggle.destroy();
                    sweepViewToggle.destroy();
                    tabs.destroy();
                    equityChart.destroy();
                    dailyChart.destroy();
                    weekdayChart.destroy();
                    pnlHistChart.destroy();
                    winDonut.destroy();
                    scatterChart.destroy();
                    mcPathsChart.destroy();
                    mcOutChart.destroy();
                    mcDdChart.destroy();
                    calendarCard.destroy();
                    tip.destroy();
                },
            };
        },
    });
}
