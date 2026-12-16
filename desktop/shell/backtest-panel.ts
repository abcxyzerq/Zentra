import { registerIcon, registerSidePanel, type InputSchema, type InputValue, type OHLCV, type WidgetContext } from '../../src/plugin';
import type { Vela } from '../../src/Vela';
import { injectStyles } from '../../src/ui';
import { timeframeToMs } from '../../src/data/timeframe';
import { createButton } from '@luxalgo/vela-ui/button';
import { Dialog } from '@luxalgo/vela-ui/dialog';
import { disposeWithin } from '@luxalgo/vela-ui/dispose';
import { DropdownMenu } from '@luxalgo/vela-ui/dropdown-menu';
import { Popover } from '@luxalgo/vela-ui/popover';
import { createSwitch } from '@luxalgo/vela-ui/switch';
import { createTabs } from '@luxalgo/vela-ui/tabs';
import { createToggleGroup } from '@luxalgo/vela-ui/toggle-group';
import { iconEl } from '@luxalgo/vela-ui/icons';
import { attrs, el } from '../lib/dom';
import { money } from '../lib/format';
import { readJson, writeJson } from '../lib/storage';
import {
    comparisonFilename,
    downloadExport,
    exportBacktestHtml,
    exportBacktestXlsx,
    exportBacktestXml,
    exportComparisonHtml,
    exportComparisonXlsx,
    exportComparisonXml,
    exportFilename,
    type BacktestExportPayload,
    type ComparisonExportPayload,
} from '../algo/backtest-export';
import type { BacktestReport, TradeDetailRow } from '../algo/backtest-report';
import {
    BacktestCancelledError,
    createBacktestRunner,
    type BacktestRunDetail,
    type SweepRunSummary,
} from '../algo/backtest-runner';
import { runMonteCarlo, type MonteCarloMethod, type MonteCarloResult, type SimulatedPathSummary } from '../algo/monte-carlo';
import { createLiveSimulation, type LiveSimulationAccumulator } from '../algo/live-simulation';
import { DEFAULT_PROPS, sharedProps, strategyPropSchema, strategyProps, type StrategyProps } from '../algo/properties';
import { colorSlots, MAX_COMPARED } from '../algo/compare';
import { checkRun, DEFAULT_RULES, neighborMedian, SPLIT_STRIDE, splitTime, type OverfitRules, type SplitCheck } from '../algo/oos';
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
import { servedSymbol } from '../indicators/symbol-alias';
import { comparisonKeys, comparisonTag, loadComparisons } from '../indicators/script/comparison';
import type { JournalTrade } from '../journal/model';
import { STYLE as JOURNAL_STYLE, card, pct, price, ratio, signed, toneClass } from '../journal/ui';
import type { PaperSpec } from '../replay/paper';
import { createTradingCalendarCard } from './backtest-calendar';
import { COMPARE_STYLE, createComparePage, slotColor, type CompareEntry, type CompareMarket } from './backtest-compare';
import { createOosView, cutLabel, OOS_STYLE } from './backtest-oos-view';
import { deletePreset, listPresets, savePreset, type PresetScore, type StrategyPreset } from './backtest-presets';
import { modal } from '../lib/modal';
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
import { changedCount, valueFields, type Values } from './strategy-values';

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
/** A duration left, rounded to what a reader needs. */
const timeLeft = (ms: number): string => (ms < 60_000 ? `about ${Math.max(1, Math.round(ms / 1000))} s` : `about ${Math.round(ms / 60_000)} min`);

const TIMEFRAME_CHOICES = ['1', '3', '5', '15', '30', '45', '60', '120', '180', '240', 'D', 'W'] as const;

const PRESETS = [
    { value: '1M', label: '1M', months: 1 },
    { value: '3M', label: '3M', months: 3 },
    { value: '6M', label: '6M', months: 6 },
    { value: '1Y', label: '1Y', months: 12 },
    { value: 'YTD', label: 'YTD', months: -1 },
    { value: 'custom', label: 'Custom', months: 0 },
] as const;

type Tab = 'compare' | 'performance' | 'trades' | 'simulation' | 'sweep';
type ExportFormat = 'html' | 'xlsx' | 'xml';
type SweepView = 'all' | 'best' | 'matrix';
type SetupSection = 'strategies' | 'markets' | 'props' | 'optimize' | 'oos';
/** What a run tests, copied when Run is pressed. */
type RunSetup = Pick<Settings, 'values' | 'props' | 'sweep'>;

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
    /** Each strategy's backtest inputs, apart from any chart it is on. Older saves also hold `props` here. */
    values: Record<string, { inputs: Values; props?: Values }>;
    /** The account and costs every strategy of a run is tested with. */
    props: Values;
    /** Prop-firm levels on the simulated paths, in percent of the starting capital. */
    prop: PropSettings;
    /** The strategies a run tests, in pick order (at most {@link MAX_COMPARED}); `strategy` is the one on view. */
    strategies: string[];
    /** Each picked strategy's color slot. */
    slots: Record<string, number>;
    /** Hold back the last `pct` (0.1 to 0.5) of the range and score runs on it apart. */
    oos: { on: boolean; pct: number };
    rules: OverfitRules;
    hideOverfit: boolean;
}

function loadRules(raw: unknown): OverfitRules {
    const v = (raw && typeof raw === 'object' ? raw : {}) as Partial<OverfitRules>;
    const nonNeg = (n: unknown, d: number) => (typeof n === 'number' && Number.isFinite(n) && n >= 0 ? n : d);
    return {
        minTrades: Math.round(nonNeg(v.minTrades, DEFAULT_RULES.minTrades)),
        minOosPF: nonNeg(v.minOosPF, DEFAULT_RULES.minOosPF),
        minKeep: nonNeg(v.minKeep, DEFAULT_RULES.minKeep),
        minNeighbor: nonNeg(v.minNeighbor, DEFAULT_RULES.minNeighbor),
        cutPeaks: v.cutPeaks === true,
    };
}

interface PropSettings {
    on: boolean;
    maxLoss: number;
    target1: number;
    target2: number;
}

const DEFAULT_PROP: PropSettings = { on: false, maxLoss: 10, target1: 5, target2: 10 };

function loadProp(raw: unknown): PropSettings {
    const v = (raw && typeof raw === 'object' ? raw : {}) as Partial<PropSettings>;
    const pctOr = (n: unknown, d: number) => (typeof n === 'number' && Number.isFinite(n) && n > 0 ? n : d);
    return { on: v.on === true, maxLoss: pctOr(v.maxLoss, DEFAULT_PROP.maxLoss), target1: pctOr(v.target1, DEFAULT_PROP.target1), target2: pctOr(v.target2, DEFAULT_PROP.target2) };
}

function loadSettings(): Settings {
    const v = readJson(SETTINGS_KEY) as Partial<Settings> | null;
    const strList = (raw: unknown): string[] => (Array.isArray(raw) ? raw.filter((x): x is string => typeof x === 'string' && x.length > 0) : []);
    const validTabs: Tab[] = ['compare', 'performance', 'trades', 'simulation', 'sweep'];
    const old = v?.tab as string | undefined;
    const rawTab = old === 'overview' ? 'performance' : old === 'log' || old === 'analysis' || old === 'report' ? 'trades' : old;
    const strategy = typeof v?.strategy === 'string' ? v.strategy : undefined;
    const picked = strList(v?.strategies).slice(0, MAX_COMPARED);
    const strategies = picked.length ? picked : strategy ? [strategy] : [];
    const oos = v?.oos && typeof v.oos === 'object' ? v.oos : { on: false, pct: 1 / 3 };
    const oosPct = typeof oos.pct === 'number' && oos.pct >= 0.1 && oos.pct <= 0.5 ? oos.pct : 1 / 3;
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
        props: sharedProps(v?.props, v?.values && typeof v.values === 'object' ? v.values : {}, strategies),
        prop: loadProp(v?.prop),
        strategies,
        slots: colorSlots(strategies, v?.slots && typeof v.slots === 'object' ? v.slots : {}),
        oos: { on: oos.on === true, pct: oosPct },
        rules: loadRules(v?.rules),
        hideOverfit: v?.hideOverfit === true,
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

/* Header: the setup summary, the status with its progress, and the actions */
.zb-topbar { display:flex; flex-wrap:wrap; align-items:center; gap:8px; padding:8px 12px; border-bottom:1px solid var(--vela-border); flex:none; }
.zb-summary { all:unset; box-sizing:border-box; flex:2 1 260px; min-width:0; display:flex; align-items:center; gap:8px; padding:5px 10px; border:1px solid var(--vela-border); border-radius:8px; background:var(--vela-surface-sunken); cursor:pointer; font-size:12px; color:var(--vela-fg-bright); }
.zb-summary:hover { border-color:var(--vela-border-strong); }
.zb-summary:focus-visible { box-shadow:0 0 0 2px var(--vela-focus); }
.zb-summary-dots { display:inline-flex; gap:3px; flex:none; }
.zb-summary-dots:empty { display:none; }
.zb-summary-text { flex:1; min-width:0; overflow:hidden; text-overflow:ellipsis; white-space:nowrap; }
.zb-summary-edit { display:inline-flex; align-items:center; gap:4px; flex:none; color:var(--vela-accent); font-weight:500; }
.zb-status { flex:1 1 200px; min-width:0; display:flex; flex-direction:column; gap:4px; font-size:11.5px; color:var(--vela-fg-muted); }
.zb-status-line { display:flex; align-items:center; gap:6px; min-width:0; }
.zb-status-line::before { content:''; flex:none; width:6px; height:6px; border-radius:50%; background:var(--vela-fg-faint); }
.zb-status[data-kind=busy] .zb-status-line::before { background:var(--vela-accent); }
.zb-status[data-kind=warn] { color:var(--vela-warning, #e5a00d); }
.zb-status[data-kind=warn] .zb-status-line::before { background:var(--vela-warning, #e5a00d); }
.zb-status[data-kind=error] { color:var(--zj-loss); }
.zb-status[data-kind=error] .zb-status-line::before { background:var(--zj-loss); }
.zb-status-text { flex:1; min-width:0; overflow:hidden; text-overflow:ellipsis; white-space:nowrap; }
.zb-status[data-kind=busy] .zb-status-text { color:var(--vela-fg-bright); }
.zb-status-eta { flex:none; white-space:nowrap; }
.zb-progress { height:4px; border-radius:2px; background:var(--vela-border); overflow:hidden; }
.zb-progress:where([hidden]) { display:none; }
.zb-progress > i { display:block; width:0; height:100%; background:var(--vela-accent); transition:width .3s ease-out; }
.zb-topbar-actions { display:flex; align-items:center; gap:6px; flex:none; margin-left:auto; }

/* Strategy on view, beside the tabs */
.zb-view { display:flex; align-items:center; gap:6px; flex:0 1 auto; min-width:0; margin-left:auto; padding:3px 0; font-size:11.5px; color:var(--vela-fg-muted); }
.zb-view:where([hidden]) { display:none; }
.zb-view-btn { all:unset; box-sizing:border-box; display:inline-flex; align-items:center; gap:6px; min-width:0; max-width:380px; padding:3px 8px; border:1px solid var(--vela-border); border-radius:7px; cursor:pointer; font-size:12px; color:var(--vela-fg-bright); }
.zb-view-btn:hover:not(:disabled) { border-color:var(--vela-border-strong); }
.zb-view-btn:focus-visible { box-shadow:0 0 0 2px var(--vela-focus); }
.zb-view-btn:disabled { cursor:default; }
.zb-view-btn:disabled > .vela-icon { display:none; }
.zb-view-btn b { font-weight:600; white-space:nowrap; }
.zb-view-run { min-width:0; overflow:hidden; text-overflow:ellipsis; white-space:nowrap; color:var(--vela-fg-muted); }

/* Setup dialog */
.zb-setup-dialog { width:min(900px, 94vw); max-width:94vw; }
.zb.zb-setup { flex-direction:row; height:auto; background:transparent; }
.zb-setup-nav { flex:0 0 190px; display:flex; flex-direction:column; gap:2px; padding:10px; border-right:1px solid var(--vela-border); background:var(--vela-surface-sunken); }
.zb-setup-nav-btn { all:unset; box-sizing:border-box; display:flex; flex-direction:column; gap:1px; padding:7px 10px; border-radius:7px; cursor:pointer; font-size:12.5px; font-weight:500; color:var(--vela-fg-bright); }
.zb-setup-nav-btn:hover { background:var(--vela-hover); }
.zb-setup-nav-btn:focus-visible { box-shadow:0 0 0 2px var(--vela-focus); }
.zb-setup-nav-btn[aria-current='true'] { background:color-mix(in srgb, var(--vela-accent) 16%, transparent); font-weight:600; }
.zb-setup-nav-meta { overflow:hidden; text-overflow:ellipsis; white-space:nowrap; font-size:11px; font-weight:400; color:var(--vela-fg-muted); }
.zb-setup-main { flex:1; min-width:0; height:min(540px, 64vh); overflow-y:auto; padding:14px 16px; }
.zb-setup-page:where(:not([hidden])) { display:flex; flex-direction:column; gap:10px; }
.zb-setup-stack { display:flex; flex-direction:column; gap:10px; }
.zb-setup-foot { display:flex; align-items:center; justify-content:flex-end; gap:8px; }
.zb-setup-count { flex:1; min-width:0; font-size:12px; color:var(--vela-fg-muted); }
.zb-setup-count[data-kind=warn] { color:var(--vela-warning, #e5a00d); }
.zb-strat-list { display:flex; flex-direction:column; gap:2px; margin-bottom:6px; }
.zb-strat-item { display:flex; flex-direction:column; gap:8px; padding:5px 6px; border-radius:8px; }
.zb-strat-item:has(.zb-strat-fields) { background:var(--vela-surface-sunken); padding-bottom:10px; }
.zb-strat-row { display:grid; grid-template-columns:auto auto minmax(0, 1fr) minmax(0, 160px) minmax(124px, auto); align-items:center; gap:8px; font-size:12.5px; }
.zb-strat-row input[type=checkbox] { margin:0; }
.zb-strat-row .zb-select { min-width:0; width:100%; }
.zb-strat-name { all:unset; overflow:hidden; text-overflow:ellipsis; white-space:nowrap; color:var(--vela-fg-bright); font-weight:500; cursor:pointer; }
.zb-strat-name:focus-visible { box-shadow:0 0 0 2px var(--vela-focus); border-radius:4px; }
.zb-inputs-note { font-size:11px; font-weight:400; color:var(--vela-fg-muted); }
.zb-sv.zb-strat-fields { min-width:0; max-height:none; overflow:visible; padding-left:26px; }
.zb-strat-links { display:flex; flex-wrap:wrap; align-items:center; gap:14px; padding-left:26px; }
.zb-opt-strats { display:flex; flex-wrap:wrap; gap:6px; }
.zb-opt-strats:where([hidden]) { display:none; }
.zb-opt-strats .zb-chip { gap:6px; padding:4px 9px; }
.zb-opt-strats small { font-size:10.5px; color:var(--vela-fg-muted); }
@container (max-width: 560px) {
  .zb.zb-setup { flex-direction:column; }
  .zb-setup-nav { flex:none; flex-direction:row; overflow-x:auto; border-right:0; border-bottom:1px solid var(--vela-border); }
  .zb-setup-nav-meta { display:none; }
  .zb-strat-row { grid-template-columns:auto auto minmax(0, 1fr) auto; }
  .zb-strat-row .zb-select { display:none; }
}

/* Tabs strip & pages */
.zb-tabs { flex:1 1 auto; min-width:0; overflow-x:auto; scrollbar-width:none; }
.zb-tabbar { flex:none; display:flex; flex-wrap:wrap; align-items:center; justify-content:space-between; gap:0 10px; padding:0 12px; border-bottom:1px solid var(--vela-border); }
.zb-tabbar:where([hidden]) { display:none; }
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
.zb-mc-prop:where(:not([hidden])) { display:inline-flex; flex-wrap:wrap; align-items:center; gap:8px 14px; }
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

/* Picked strategies, run settings and the strategy on view */
.zb-chip-x { all:unset; flex:none; width:16px; height:16px; border-radius:50%; display:inline-flex; align-items:center; justify-content:center; font-size:10px; color:var(--vela-fg-muted); cursor:pointer; }
.zb-chip-x:focus-visible { box-shadow:0 0 0 2px var(--vela-focus); border-radius:999px; }
.zb-chip-x:hover { background:var(--vela-hover); color:var(--vela-fg-bright); }
.zb-oos-pct { display:flex; align-items:center; gap:6px; font-size:11.5px; color:var(--vela-fg-muted); }
.zb-oos-pct input[type=range] { flex:1; min-width:60px; accent-color:var(--vela-accent); }
.zb-oos-pct b { color:var(--vela-fg-bright); }
.zb-oos-line { display:flex; gap:2px; height:18px; margin:8px 0 4px; font-size:10px; font-weight:600; }
.zb-oos-line > span { display:flex; align-items:center; padding:0 6px; border-radius:4px; overflow:hidden; white-space:nowrap; }
.zb-oos-is { background:color-mix(in srgb, var(--vela-accent) 22%, transparent); color:var(--vela-fg-bright); }
.zb-oos-oos { background:repeating-linear-gradient(135deg, color-mix(in srgb, var(--vela-accent) 30%, transparent) 0 4px, transparent 4px 7px); color:var(--vela-fg-bright); justify-content:flex-end; }
.zb-subcard[data-off='true'] .zb-oos-body { opacity:.45; }

/* Presets */
.zb-preset-pop { width:300px; }
.zb-preset-list { display:flex; flex-direction:column; gap:2px; max-height:260px; overflow-y:auto; }
.zb-preset-item { display:grid; grid-template-columns:minmax(0, 1fr) auto auto; align-items:center; gap:4px 6px; padding:6px 7px; border-radius:6px; }
.zb-preset-item:hover { background:var(--vela-hover); }
.zb-preset-item b { overflow:hidden; text-overflow:ellipsis; white-space:nowrap; font-weight:500; color:var(--vela-fg-bright); }
.zb-preset-item small { grid-column:1 / -1; color:var(--vela-fg-muted); font-size:11px; }
.zb-preset-chips { display:flex; flex-wrap:wrap; gap:4px; }
.zb-preset-chips > span { padding:2px 7px; border-radius:999px; background:var(--vela-surface-sunken); font-size:11.5px; color:var(--vela-fg); }
.zb-field { display:flex; flex-direction:column; gap:4px; font-size:11.5px; color:var(--vela-fg-muted); }
.zb-field input[type=text] { box-sizing:border-box; width:100%; padding:6px 8px; border:1px solid var(--vela-border); border-radius:6px; background:var(--vela-surface-sunken); color:var(--vela-fg-bright); font:13px/1.3 var(--vela-font, sans-serif); }
.zb-field input[type=text]:focus { outline:none; border-color:var(--vela-accent); }
.zb-score { display:grid; grid-template-columns:repeat(3, minmax(0, 1fr)); gap:8px; padding:10px; border-radius:8px; background:var(--vela-surface-sunken); }

/* Sweep table: pinned header, checks, save button */
.zb-pin { max-height:70vh; overflow:auto; }
.zb-pin thead th { position:sticky; top:0; z-index:1; background:var(--zj-card, var(--vela-surface-sunken)); box-shadow:inset 0 -1px 0 var(--vela-border); }
.zb-pin thead tr.zb-grp th { height:14px; padding:4px 8px 2px; font-size:10px; font-weight:600; letter-spacing:.07em; text-transform:uppercase; text-align:left; box-shadow:none; border-bottom:0; }
.zb-pin thead tr.zb-grp + tr th { top:20px; }
.zb-check { display:inline-block; font-size:10.5px; font-weight:600; padding:1px 7px; border-radius:999px; white-space:nowrap; }
.zb-check[data-v=ok] { background:color-mix(in srgb, var(--zj-profit) 18%, transparent); color:var(--zj-profit); }
.zb-check[data-v=warn] { background:color-mix(in srgb, var(--vela-warning, #e5a00d) 18%, transparent); color:var(--vela-warning, #c98500); }
.zb-check[data-v=bad] { background:color-mix(in srgb, var(--zj-loss) 18%, transparent); color:var(--zj-loss); }
.zb-check[data-v=peak] { background:none; box-shadow:inset 0 0 0 1px color-mix(in srgb, var(--vela-warning, #e5a00d) 60%, transparent); color:var(--vela-warning, #c98500); margin-left:4px; cursor:help; }
.zb-star { all:unset; cursor:pointer; padding:0 4px; border-radius:4px; color:var(--vela-fg-muted); font-size:13px; }
.zb-star:hover { color:var(--vela-accent); background:var(--vela-hover); }
.zb-tbl tr.zb-dim td { opacity:.55; }

/* Container responsive breakpoints (handles 340px-400px right sidebar cleanly with zero overlap) */
@container (max-width: 820px) {
  .zb-kpi-7 { grid-template-columns:repeat(3, minmax(0, 1fr)); }
  .zb-kpi-5 { grid-template-columns:repeat(3, minmax(0, 1fr)); }
}
@container (max-width: 640px) {
  .zb-topbar { padding:8px 10px; }
  .zb-status { order:3; flex-basis:100%; }
  .zb-hide-narrow { display:none !important; }
  .zb-grid-2 { grid-template-columns:minmax(0, 1fr); }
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

const fmtSignedPct = (v: number): string => `${v > 0 ? '+' : v < 0 ? '−' : ''}${Math.abs(v).toFixed(1)}%`;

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
    from: number;
    to: number;
    /** The out-of-sample split, or null when the run had no check. */
    split: number | null;
}

/** One strategy's part of a run. */
interface StrategyResult {
    id: string;
    name: string;
    context: CompletedTestContext;
    /** Best first. */
    runs: MarketRun[];
    bestDetails: Map<string, BacktestRunDetail>;
    sweptKeys: string[];
    axes: SweepAxis[];
    inputsSchema: InputSchema[];
    /** Each market's per-combination split figures, by `symbol|timeframe`. */
    splitStats: Map<string, Float64Array>;
    /** Markets that failed while the others ran, and markets whose history starts after the range does. */
    notes: string[];
    /** Whether a market's history started late. */
    shortHistory: boolean;
}

const sameValues = (a: Values, b: Values): boolean => {
    const ka = Object.keys(a);
    return ka.length === Object.keys(b).length && ka.every((k) => a[k] === b[k]);
};

/** Point the Backtest panel at `strategyId` alone on one market with `inputs`; the panel reads it when it opens. */
export function queueBacktest(strategyId: string, symbol: string, timeframe: string, inputs: Values): void {
    const settings = loadSettings();
    settings.strategy = strategyId;
    settings.strategies = [strategyId];
    settings.slots = colorSlots(settings.strategies, settings.slots);
    settings.symbols = [symbol];
    settings.timeframes = [timeframe];
    settings.values[strategyId] = { ...settings.values[strategyId], inputs: { ...inputs } };
    writeJson(SETTINGS_KEY, settings);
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
            injectStyles('zentra-backtest-compare-style', COMPARE_STYLE + OOS_STYLE);

            const runner = createBacktestRunner();
            const settings = loadSettings();
            const save = () => writeJson(SETTINGS_KEY, settings);
            const tip = createChartTooltip(ctx.host);

            let chart: Vela | undefined;
            let runId = 0;
            let detailId = 0;
            let busy = false;
            let liveRefreshTimer: ReturnType<typeof setInterval> | null = null;
            let liveSim: LiveSimulationAccumulator | null = null;
            let liveCapital = 100_000;
            let filtersOpen = false;
            let curveMode: 'equity' | 'drawdown' = 'equity';
            let offChart = () => {};

            let allRuns: MarketRun[] = [];
            /** The last run's results by strategy; the one on view is loaded into the state below. */
            const results = new Map<string, StrategyResult>();
            let viewId: string | null = null;
            /** Input schemas by script source. */
            const schemaCache = new Map<string, InputSchema[]>();
            let runningName = '';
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
            let testedStatus: { text: string; kind: 'info' | 'warn' | 'error'; detail?: string } = { text: '', kind: 'info' };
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

            // ── 1. Header: what the run tests, its status and the actions ───────────────────────
            const summaryDots = el('span', 'zb-summary-dots');
            const summaryText = el('span', 'zb-summary-text');
            const setupBtn = el(
                'button',
                { type: 'button', className: 'zb-summary', ariaLabel: 'Backtest setup', ariaHasPopup: 'dialog' },
                summaryDots,
                summaryText,
                el('span', 'zb-summary-edit', iconEl('desktop-sliders'), el('span', 'zb-hide-narrow', 'Setup')),
            );
            setupBtn.addEventListener('click', () => openSetup());

            const statusText = el('span', 'zb-status-text');
            const statusEta = el('span', 'zb-status-eta');
            const progressFill = el('i');
            const progressBar = attrs(el('div', 'zb-progress', progressFill), { role: 'progressbar', 'aria-label': 'Backtest progress', 'aria-valuemin': '0', 'aria-valuemax': '100' });
            progressBar.hidden = true;
            const status = el('div', 'zb-status', el('div', 'zb-status-line', statusText, statusEta), progressBar);

            const runBtn = createButton({ text: 'Run', icon: 'desktop-backtest-play', variant: 'default', size: 'sm', onClick: () => void run() });
            const stopBtn = createButton({ text: 'Stop', icon: 'desktop-backtest-stop', variant: 'destructive', size: 'sm', onClick: () => stopRun() });
            stopBtn.el.hidden = true;

            const exportBtn = el('button', { type: 'button', className: 'zb-hbtn', ariaLabel: 'Export report' }, iconEl('desktop-export'), el('span', 'zb-hide-narrow', 'Export'), iconEl('chevron-down'));
            const exportMenu = new DropdownMenu({
                trigger: exportBtn,
                host: ctx.host,
                items: [],
                minWidth: '240px',
                onSelect: (id) => runExport(id),
            });

            const topbar = el('div', 'zb-topbar', setupBtn, status, el('div', 'zb-topbar-actions', runBtn.el, stopBtn.el, exportBtn));

            // ── 2. Setup dialog sections ────────────────────────────────────────────────────────
            const symbolsText = el('span');
            const symbolsBtn = el('button', { type: 'button', className: 'zb-pick', ariaLabel: 'Symbols' }, symbolsText, iconEl('chevron-down'));
            const tfsText = el('span');
            const tfsBtn = el('button', { type: 'button', className: 'zb-drop', ariaLabel: 'Timeframes' }, tfsText, iconEl('chevron-down'));

            const marketsCard = el(
                'div',
                'zb-subcard',
                el('div', 'zb-sec-head', el('span', 'zb-sec-title', 'Markets')),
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
            const sweepTitle = el('span', 'zb-sec-title');
            const sweepRows = el('div', 'zb-sweep-rows');
            const sweepNote = el('div', 'zb-sweep-note');
            const sweepBox = el(
                'div',
                'zb-subcard',
                el('div', 'zb-sweep-head', sweepTitle, sweepSwitch.el),
                sweepRows,
                sweepNote,
            );

            const pickedNote = el('span', 'zb-card-sub');
            const stratList = el('div', 'zb-strat-list');
            const strategiesCard = el(
                'div',
                'zb-subcard',
                el('div', 'zb-sec-head', el('span', 'zb-sec-title', 'Strategies'), pickedNote),
                stratList,
                el('div', 'zb-card-sub', 'Each strategy keeps its own inputs. The account and costs on Properties apply to all of them.'),
            );

            const optimizeStrats = el('div', 'zb-opt-strats');
            const optimizeCard = el('div', 'zb-setup-stack', optimizeStrats, sweepBox);

            const ownSize = createSwitch({
                size: 'sm',
                label: 'Order size from each script',
                onCheckedChange: (own) => {
                    const next = { ...settings.props };
                    if (own) {
                        delete next.order_size;
                        delete next.order_size_type;
                    } else {
                        next.order_size = DEFAULT_PROPS.size;
                        next.order_size_type = 'Lots';
                    }
                    settings.props = next;
                    save();
                    renderProps();
                    syncStatus();
                },
            });
            const propsFields = el('div', 'zb-sv');
            const propsCard = el(
                'div',
                'zb-subcard',
                el('div', 'zb-sec-head', el('span', 'zb-sec-title', 'Account and costs'), el('span', 'zb-card-sub', 'Same for every strategy in the run')),
                el('div', 'zb-sv-row', el('span', '', 'Order size from each script'), ownSize.el),
                propsFields,
                el('div', 'zb-card-sub', 'With order size from each script on, each strategy trades the size its strategy() call gives. Turn it off to give every strategy the same size.'),
            );

            const oosPctText = el('b');
            const oosRange = el('input', { type: 'range', min: '10', max: '50', step: '5', value: String(Math.round(settings.oos.pct * 100)), ariaLabel: 'Share held out of sample' });
            oosRange.addEventListener('input', () => {
                settings.oos.pct = Number(oosRange.value) / 100;
                save();
                renderOos();
                syncStatus();
            });
            const oosIs = el('span', 'zb-oos-is');
            const oosOos = el('span', 'zb-oos-oos');
            const oosNote = el('div', 'zb-card-sub');
            const oosSwitch = createSwitch({
                size: 'sm',
                label: 'Out-of-sample check',
                defaultChecked: settings.oos.on,
                onCheckedChange: (on) => {
                    settings.oos.on = on;
                    save();
                    renderOos();
                    syncStatus();
                },
            });
            const oosCard = el(
                'div',
                'zb-subcard',
                el('div', 'zb-sec-head', el('span', 'zb-sec-title', 'Out-of-sample check'), oosSwitch.el),
                el(
                    'div',
                    'zb-oos-body',
                    el('label', 'zb-oos-pct', el('span', '', 'Hold out the last'), oosPctText, oosRange),
                    el('div', 'zb-oos-line', oosIs, oosOos),
                    oosNote,
                ),
            );

            // ── 3. Tab Strip (5 Tabs) ───────────────────────────────────────────────────────────
            const viewDot = el('i', 'zc-dot');
            const viewName = el('b');
            const viewRun = el('span', 'zb-view-run');
            const viewBtn = el('button', { type: 'button', className: 'zb-view-btn', ariaLabel: 'Strategy and run on view' }, viewDot, viewName, viewRun, iconEl('chevron-down'));
            const viewMenu = new DropdownMenu({ trigger: viewBtn, host: ctx.host, items: [], minWidth: '220px', onSelect: (id) => viewStrategy(id) });
            const viewBox = el('div', 'zb-view', el('span', 'zb-view-label zb-hide-narrow', 'Viewing'), viewBtn);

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
            const tradesPage = el('div', 'zb-page', analysisTopCard, durationCard, logCard);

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

            const propInput = (key: 'maxLoss' | 'target1' | 'target2', label: string) => {
                const input = el('input', { type: 'number', step: '0.5', min: '0.5', value: String(settings.prop[key]), className: 'zb-num zb-mc-mult', ariaLabel: label });
                input.addEventListener('change', () => {
                    const n = Number(input.value);
                    if (!Number.isFinite(n) || n <= 0) {
                        input.value = String(settings.prop[key]);
                        return;
                    }
                    settings.prop[key] = n;
                    save();
                    syncPropLevels();
                });
                return el('span', 'zb-mc-ctrl', label, input, '%');
            };
            const propFields = el('span', 'zb-mc-prop', propInput('maxLoss', 'Max loss'), propInput('target1', 'Target 1'), propInput('target2', 'Target 2'));
            propFields.hidden = !settings.prop.on;
            const propSwitch = createSwitch({
                size: 'sm',
                label: 'Prop firm levels',
                defaultChecked: settings.prop.on,
                onCheckedChange: (on) => {
                    settings.prop.on = on;
                    propFields.hidden = !on;
                    save();
                    syncPropLevels();
                },
            });
            const mcControls = el(
                'div',
                'zb-mc-controls',
                el('span', 'zb-mc-ctrl', 'Method', mcMethodToggle.el),
                el('span', 'zb-mc-ctrl', 'Drawdown ≥', mcDdToggle.el, mcCustomMult, '×'),
                el('span', 'zb-mc-ctrl', 'Unit', mcUnitToggle.el),
                el('span', 'zb-mc-ctrl', propSwitch.el, 'Prop firm'),
                propFields,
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
            /** Prop levels in money, from the capital of the run on screen or the test running. */
            const syncPropLevels = () => {
                const p = settings.prop;
                const capital = busy && liveSim ? liveCapital : (last?.props.capital ?? liveCapital);
                mcPathsChart.setLevels(p.on ? { loss: (-p.maxLoss / 100) * capital, target1: (p.target1 / 100) * capital, target2: (p.target2 / 100) * capital } : null);
            };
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

            const sweepTableWrap = el('div', 'zb-table-wrap zb-pin');
            const sweepTableCard = card('', sweepTableWrap);
            const oosView = createOosView(
                tip,
                (rules) => {
                    settings.rules = rules;
                    save();
                    renderSweepTab();
                    renderCompare();
                },
                (on) => {
                    settings.hideOverfit = on;
                    save();
                    renderSweepTab();
                },
            );
            const sweepPage = el(
                'div',
                'zb-page',
                oosView.el,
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
            const comparePage = createComparePage(tip, (id) => viewStrategy(id, true));
            const pages: Record<Tab, HTMLElement> = {
                compare: comparePage.el,
                performance: perfPage,
                trades: tradesPage,
                simulation: simPage,
                sweep: sweepPage,
            };
            const tabs = createTabs({
                items: [
                    { value: 'compare', label: 'Compare' },
                    { value: 'performance', label: 'Performance' },
                    { value: 'trades', label: 'Trades' },
                    { value: 'simulation', label: 'Simulation' },
                    { value: 'sweep', label: 'Sweep' },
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
            const tabBar = el('div', 'zb-tabbar', tabs.el, viewBox);
            const rootEl = el('div', 'zj zb', topbar, tabBar, comparePage.el, perfPage, tradesPage, simPage, sweepPage, empty);
            body.append(rootEl);

            // ── Core helpers & state sync ───────────────────────────────────────────────────────
            const hasSweepRuns = (): boolean => (testContext?.totalTested ?? 0) > 1 || allRuns.length > 1;

            const showPage = () => {
                const has = busy || last !== null || allRuns.length > 0;
                const multi = hasSweepRuns();
                const comparing = compareIds().length >= 2;
                tabs.setHidden('sweep', !multi);
                tabs.setHidden('compare', !comparing);
                if ((!multi && settings.tab === 'sweep') || (!comparing && settings.tab === 'compare')) {
                    settings.tab = 'performance';
                    tabs.setValue('performance');
                }
                viewBox.hidden = !viewId || settings.tab === 'compare';
                empty.hidden = has;
                tabBar.hidden = !has;
                exportBtn.disabled = !last;
                renderExportMenu();
                mcLiveTag.hidden = !busy;
                for (const [value, page] of Object.entries(pages)) page.hidden = !has || value !== settings.tab;
                if (has) {
                    requestAnimationFrame(() => {
                        if (settings.tab === 'performance') {
                            equityChart.redraw();
                            dailyChart.redraw();
                            weekdayChart.redraw();
                        } else if (settings.tab === 'trades') {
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

            const setStatus = (text: string, kind: 'info' | 'busy' | 'warn' | 'error' = 'info', detail = '') => {
                statusText.textContent = text;
                statusEta.textContent = '';
                status.dataset.kind = kind;
                status.title = detail ? `${text}\n${detail}` : text;
                progressBar.hidden = true;
            };

            /** The running backtest's place: runs done of the total, and what it works on. */
            const progress = { done: 0, total: 0, startedAt: 0, label: '' };
            const renderProgress = () => {
                const { done, total } = progress;
                const pct = total > 0 ? Math.min(100, Math.floor((done / total) * 100)) : 0;
                const elapsed = Date.now() - progress.startedAt;
                const left = done > 0 && done < total && elapsed > 2000 ? (elapsed / done) * (total - done) : null;
                statusText.textContent = `${total > 1 ? `${done.toLocaleString('en-US')} / ${count(total, 'run')}` : 'Running'}${progress.label ? ` · ${progress.label}` : ''}`;
                statusEta.textContent = total > 1 ? `${pct}%${left === null ? '' : ` · ${timeLeft(left)} left`}` : '';
                status.dataset.kind = 'busy';
                status.title = statusText.textContent;
                progressBar.hidden = false;
                progressFill.style.width = `${pct}%`;
                progressBar.setAttribute('aria-valuenow', String(pct));
            };

            const setEmpty = (title: string, text: string) => {
                empty.replaceChildren(el('b', '', title), text);
            };

            const strategies = () => scriptStore.list().filter((s) => isStrategy(s.source));
            const nameOf = (id: string): string => scriptStore.get(id)?.name || 'Untitled strategy';
            /** The strategies a run tests, in pick order: the ones that still exist as strategies. */
            const pickedIds = (): string[] =>
                settings.strategies.filter((id) => {
                    const s = scriptStore.get(id);
                    return !!s && isStrategy(s.source);
                });
            /** The picked strategies the last run has results for. */
            const compareIds = (): string[] => pickedIds().filter((id) => results.has(id));
            const slotOf = (id: string): number => settings.slots[id] ?? 0;
            const schemaOf = (id: string): InputSchema[] => {
                const src = scriptStore.get(id)?.source ?? '';
                return schemaCache.get(src) ?? (schema.source === src ? schema.inputs : []);
            };
            const viewed = (): StrategyResult | undefined => (viewId ? results.get(viewId) : undefined);
            const valuesOf = (id: string): { inputs: Values } => ({ inputs: settings.values[id]?.inputs ?? {} });
            const current = () => (settings.strategy ? scriptStore.get(settings.strategy) : undefined);
            const targetSymbols = (): string[] => (settings.symbols.length ? settings.symbols : chart?.market.symbol ? [chart.market.symbol] : []);
            const targetTimeframes = (): string[] => (settings.timeframes.length ? settings.timeframes : chart?.market.timeframe ? [chart.market.timeframe] : []);
            const titleOf = (key: string): string => (viewed()?.inputsSchema ?? schema.inputs).find((i) => i.key === key)?.title || key;

            const sweepCfg = (id = settings.strategy): SweepConfig | undefined => {
                if (!id) return undefined;
                const cfg = (settings.sweep[id] ??= { on: false, ranges: {}, choices: {} });
                cfg.choices ??= {};
                return cfg;
            };

            const sweptAxes = (id = settings.strategy, cfg = sweepCfg(id)): SweepAxis[] => {
                if (!cfg?.on || !id) return [];
                const axes: SweepAxis[] = [];
                for (const i of schemaOf(id).filter(sweepable)) {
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

            const totalRunCount = (): number => targetSymbols().length * targetTimeframes().length * pickedIds().reduce((n, id) => n + sweepCount(sweptAxes(id)), 0);

            const currentConfigKey = (): string => {
                const ids = pickedIds();
                if (!ids.length || !chart) return '';
                return JSON.stringify([
                    ids.map((id) => [id, scriptStore.get(id)?.source, valuesOf(id), sweepCfg(id)]),
                    settings.props,
                    settings.oos,
                    targetSymbols(),
                    targetTimeframes(),
                    settings.preset,
                    settings.preset === 'custom' ? (settings.from ?? '') : '',
                    settings.preset === 'custom' ? (settings.to ?? '') : '',
                ]);
            };

            const renderAction = () => {
                runBtn.el.hidden = busy;
                stopBtn.el.hidden = !busy;
                const ready = !!pickedIds().length && !!chart && !!targetSymbols().length && !!targetTimeframes().length;
                runBtn.setDisabled(!ready);
                setupRunBtn?.setDisabled(busy || !ready);
            };

            const syncStatus = () => {
                renderSummary();
                renderOptimizeStrats();
                renderExportMenu();
                if (busy) return;
                const list = strategies();
                if (!pickedIds().length || !chart) {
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
                    setStatus(total > WARN_RUNS ? `${count(total, 'run')} ready · settings changed` : 'Settings changed · run again to update', total > WARN_RUNS ? 'warn' : 'info');
                } else if (testedStatus.text) {
                    setStatus(testedStatus.text, testedStatus.kind, testedStatus.detail);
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
                renderOos();
            };

            const renderOos = () => {
                const r = range();
                const pct = settings.oos.pct;
                const split = splitTime(r.from, r.to, pct);
                oosPctText.textContent = `${Math.round(pct * 100)}%`;
                oosRange.value = String(Math.round(pct * 100));
                oosIs.style.flex = String(1 - pct);
                oosOos.style.flex = String(pct);
                oosIs.textContent = `In sample · ${shortDateNoYear(r.from)} – ${shortDateNoYear(split)}`;
                oosOos.textContent = `OOS · ${shortDateNoYear(split)} – ${shortDateNoYear(r.to)}`;
                oosNote.textContent = settings.oos.on
                    ? 'Sweeps rank on the in-sample part only. The held-back part scores them and the overfit rules flag what did not carry over.'
                    : 'Off: every run uses the whole range.';
                oosCard.dataset.off = String(!settings.oos.on);
                oosSwitch.setChecked(settings.oos.on);
                renderSummary();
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

            /** The strategy whose inputs are open in the Setup dialog. */
            let expandedId: string | null = null;

            const strategyRow = (x: { id: string; name: string; source: string }, ids: string[]): HTMLElement => {
                const on = ids.includes(x.id);
                const label = x.name || 'Untitled strategy';
                const open = expandedId === x.id;
                const box = el('input', { type: 'checkbox', checked: on, ariaLabel: `Test ${label}` });
                box.disabled = !on && ids.length >= MAX_COMPARED;
                box.addEventListener('change', () => (box.checked ? choose(x.id) : unpick(x.id)));
                const dot = el('i', 'zc-dot');
                dot.style.background = on ? slotColor(slotOf(x.id)) : 'transparent';
                const toggle = () => {
                    expandedId = open ? null : x.id;
                    renderPicker();
                };
                const name = el('button', { type: 'button', className: 'zb-strat-name', textContent: label, title: open ? 'Hide inputs' : 'Show inputs' });
                name.addEventListener('click', toggle);
                const presets = listPresets(x.id);
                const sel = el(
                    'select',
                    { className: 'zb-select', ariaLabel: `Preset of ${label}` },
                    el('option', { value: '', textContent: presets.length ? 'Custom inputs' : 'No presets' }),
                    ...presets.map((p) => el('option', { value: p.id, textContent: p.name })),
                );
                const syncPreset = () => (sel.value = presets.find((p) => sameValues(p.inputs, valuesOf(x.id).inputs))?.id ?? '');
                syncPreset();
                sel.disabled = !presets.length;
                sel.addEventListener('change', () => {
                    const p = presets.find((q) => q.id === sel.value);
                    if (p) applyPreset(x.id, p);
                });
                const known = schemaCache.get(x.source);
                const changedText = () => {
                    const n = known ? changedCount(known, valuesOf(x.id).inputs) : Object.keys(valuesOf(x.id).inputs).length;
                    return n ? `${n} changed` : 'default';
                };
                const changed = el('span', 'zb-inputs-note', changedText());
                const inputsBtn = el('button', { type: 'button', className: 'zb-hbtn zb-inputs-btn' }, el('span', '', 'Inputs'), changed, iconEl(open ? 'chevron-up' : 'chevron-down'));
                inputsBtn.setAttribute('aria-expanded', String(open));
                inputsBtn.addEventListener('click', toggle);
                const row = el('div', 'zb-strat-row', box, dot, name, sel, inputsBtn);
                if (!open) return el('div', 'zb-strat-item', row);

                const fields = el('div', 'zb-sv zb-strat-fields');
                if (known) {
                    const rows = valueFields(ctx.host, known, valuesOf(x.id).inputs, (key, value) => {
                        settings.values[x.id] = { inputs: { ...valuesOf(x.id).inputs, [key]: value } };
                        save();
                        changed.textContent = changedText();
                        syncPreset();
                        renderSweep();
                        syncStatus();
                    });
                    fields.append(...(rows.length ? rows : [el('span', 'zb-card-sub', 'This strategy has no inputs.')]));
                } else if (busy) {
                    fields.append(el('span', 'zb-card-sub', 'Its inputs show once the run ends.'));
                } else {
                    fields.append(el('span', 'zb-card-sub', 'Reading its inputs…'));
                    runner
                        .schema(x.source)
                        .then((inputs) => {
                            schemaCache.set(x.source, inputs);
                            if (expandedId === x.id) renderPicker();
                        })
                        .catch((err: unknown) => fields.replaceChildren(el('span', 'zb-card-sub', err instanceof Error ? err.message : String(err))));
                }
                const saveAs = el('button', { type: 'button', className: 'zb-link-btn', textContent: 'Save as preset…' });
                saveAs.addEventListener('click', () => openSavePreset(x.id, null));
                const manage = el('button', { type: 'button', className: 'zb-link-btn', textContent: 'Presets…' });
                manage.addEventListener('click', () => openPresets(manage, x.id));
                const reset = el('button', { type: 'button', className: 'zb-muted-btn', textContent: 'Reset to script defaults' });
                reset.addEventListener('click', () => {
                    settings.values[x.id] = { inputs: {} };
                    save();
                    renderPicker();
                    renderSweep();
                    syncStatus();
                });
                return el('div', 'zb-strat-item', row, fields, el('div', 'zb-strat-links', saveAs, ...(presets.length ? [manage] : []), reset));
            };

            const renderPicker = () => {
                const list = strategies();
                const ids = pickedIds();
                settings.slots = colorSlots(ids, settings.slots);
                disposeWithin(stratList);
                stratList.replaceChildren(
                    ...(list.length ? list.map((x) => strategyRow(x, ids)) : [el('span', 'zb-card-sub', 'Create a strategy in the Script panel first.')]),
                );
                pickedNote.textContent = `${ids.length} of ${MAX_COMPARED} picked`;
                renderOptimizeStrats();
                renderViewing();
                renderAction();
                renderSummary();
            };

            /** The picked strategies as chips: the one pressed is the one the sweep below edits. */
            const renderOptimizeStrats = () => {
                const ids = pickedIds();
                optimizeStrats.replaceChildren(
                    ...ids.map((id) => {
                        const dot = el('i', 'zc-dot');
                        dot.style.background = slotColor(slotOf(id));
                        const combos = sweepCount(sweptAxes(id));
                        const state = !sweepCfg(id)?.on ? 'off' : combos > 1 ? count(combos, 'combination') : 'no ranges yet';
                        const chip = el('button', { type: 'button', className: 'zb-chip' }, dot, el('span', '', nameOf(id)), el('small', '', state));
                        chip.setAttribute('aria-pressed', String(id === settings.strategy));
                        chip.addEventListener('click', () => editStrategy(id));
                        return chip;
                    }),
                );
                optimizeStrats.hidden = ids.length < 2;
                sweepTitle.textContent = settings.strategy ? `Sweep inputs of ${nameOf(settings.strategy)}` : 'Sweep inputs';
            };

            const renderProps = () => {
                const own = !('order_size' in settings.props) && !('order_size_type' in settings.props);
                ownSize.setChecked(own);
                const shown = strategyPropSchema(DEFAULT_PROPS.size).filter((p) => !own || (p.key !== 'order_size' && p.key !== 'order_size_type'));
                disposeWithin(propsFields);
                propsFields.replaceChildren(
                    ...valueFields(ctx.host, shown, settings.props, (key, value) => {
                        settings.props = { ...settings.props, [key]: value };
                        save();
                        renderSummary();
                        syncStatus();
                    }),
                );
                renderSummary();
            };

            /** The header's one-line account of what Run tests, and the counts beside each Setup section. */
            const renderSummary = () => {
                const ids = pickedIds();
                const syms = targetSymbols();
                const tfs = targetTimeframes();
                const preset = PRESETS.find((p) => p.value === settings.preset);
                const r = range();
                const rangeText = preset && preset.value !== 'custom' ? preset.label : `${shortDateNoYear(r.from)} – ${shortDate(r.to)}`;
                const swept = ids.filter((id) => sweptAxes(id).length > 0).length;
                summaryDots.replaceChildren(
                    ...ids.map((id) => {
                        const dot = el('i', 'zc-dot');
                        dot.style.background = slotColor(slotOf(id));
                        return dot;
                    }),
                );
                const parts = [
                    ids.length === 1 ? nameOf(ids[0]!) : ids.length ? count(ids.length, 'strategy').replace('strategys', 'strategies') : 'Pick a strategy',
                    syms.length === 1 ? displaySymbol(syms[0]!) : count(syms.length, 'symbol'),
                    tfs.length === 1 ? tfLabel(tfs[0]!) : count(tfs.length, 'timeframe'),
                    rangeText,
                    ...(settings.oos.on ? [`OOS ${Math.round(settings.oos.pct * 100)}%`] : []),
                    ...(swept ? ['Sweep'] : []),
                ];
                summaryText.textContent = parts.join(' · ');
                setupBtn.title = `${parts.join(' · ')}\nClick to change the setup.`;

                const props = strategyProps(settings.props, DEFAULT_PROPS.size);
                const meta: Record<SetupSection, string> = {
                    strategies: `${ids.length} picked`,
                    markets: `${count(syms.length, 'symbol')} · ${tfs.length} TF · ${rangeText}`,
                    props: `${money(props.capital)} USD · 1:${props.leverage}`,
                    optimize: swept ? `${swept} swept` : 'Off',
                    oos: settings.oos.on ? `Last ${Math.round(settings.oos.pct * 100)}%` : 'Off',
                };
                for (const [id, m] of navMeta) m.textContent = meta[id];
                const total = totalRunCount();
                setupCount.textContent = `${count(ids.length, 'strategy').replace('strategys', 'strategies')} · ${count(syms.length * tfs.length, 'market')} · ${count(total, 'run')}`;
                setupCount.dataset.kind = total > WARN_RUNS ? 'warn' : 'info';
            };

            /** The strategy on view in the tabs, with the market and inputs of its run on view. */
            const renderViewing = () => {
                const id = viewId;
                viewBox.hidden = !id || settings.tab === 'compare';
                if (!id) return;
                const ids = compareIds();
                viewDot.style.background = slotColor(slotOf(id));
                viewName.textContent = nameOf(id);
                viewMenu.setItems(ids.map((x) => ({ id: x, label: nameOf(x), checked: x === id })));
                viewBtn.disabled = ids.length < 2;
            };

            /** Put a strategy's results on view, without touching the setup. */
            const viewStrategy = (id: string, openPerformance = false) => {
                if (results.has(id) && viewId !== id) showResult(id);
                if (openPerformance) {
                    settings.tab = 'performance';
                    tabs.setValue('performance');
                    save();
                }
                renderViewing();
                showPage();
            };

            /** Make a picked strategy the one the sweep settings edit. */
            const editStrategy = (id: string) => {
                if (!scriptStore.get(id)) return;
                if (settings.strategy !== id) {
                    settings.strategy = id;
                    save();
                    renderSweep(true);
                }
                renderPicker();
                syncStatus();
            };

            /** Add a strategy to the run (up to the cap). */
            const choose = (id: string) => {
                if (!scriptStore.get(id)) return;
                if (!pickedIds().includes(id)) {
                    if (pickedIds().length >= MAX_COMPARED) return;
                    settings.strategies = [...pickedIds(), id];
                    settings.slots = colorSlots(settings.strategies, settings.slots);
                    save();
                }
                editStrategy(id);
                if (results.has(id)) viewStrategy(id);
                loadSchema();
                renderMarket();
            };

            const unpick = (id: string) => {
                settings.strategies = pickedIds().filter((x) => x !== id);
                settings.slots = colorSlots(settings.strategies, settings.slots);
                if (settings.strategy === id) {
                    const next = settings.strategies[0];
                    if (next) settings.strategy = next;
                    else delete settings.strategy;
                    renderSweep(true);
                    loadSchema();
                }
                if (expandedId === id) expandedId = null;
                save();
                if (viewId === id) {
                    const next = compareIds()[0];
                    if (next) showResult(next);
                }
                renderPicker();
                renderCompare();
                renderMarket();
                showPage();
                syncStatus();
            };

            // ── Setup dialog ────────────────────────────────────────────────────────────────────
            const SETUP_SECTIONS: Array<[SetupSection, string, HTMLElement]> = [
                ['strategies', 'Strategies & inputs', el('div', 'zb-setup-page', strategiesCard)],
                ['markets', 'Markets & dates', el('div', 'zb-setup-page', marketsCard, rangeCard)],
                ['props', 'Properties', el('div', 'zb-setup-page', propsCard)],
                ['optimize', 'Optimize', el('div', 'zb-setup-page', optimizeCard)],
                ['oos', 'Out-of-sample', el('div', 'zb-setup-page', oosCard)],
            ];
            const navMeta = new Map<SetupSection, HTMLElement>();
            const navBtns = new Map<SetupSection, HTMLButtonElement>();
            const showSection = (id: SetupSection) => {
                for (const [key, btn] of navBtns) btn.setAttribute('aria-current', String(key === id));
                for (const [key, , page] of SETUP_SECTIONS) page.hidden = key !== id;
            };
            const setupNav = el(
                'nav',
                { className: 'zb-setup-nav', ariaLabel: 'Setup sections' },
                ...SETUP_SECTIONS.map(([id, title]) => {
                    const meta = el('span', 'zb-setup-nav-meta');
                    navMeta.set(id, meta);
                    const btn = el('button', { type: 'button', className: 'zb-setup-nav-btn' }, el('span', '', title), meta);
                    btn.addEventListener('click', () => showSection(id));
                    navBtns.set(id, btn);
                    return btn;
                }),
            );
            const setupBody = el('div', 'zj zb zb-setup', setupNav, el('div', 'zb-setup-main', ...SETUP_SECTIONS.map(([, , page]) => page)));
            const setupCount = el('span', 'zb-setup-count');
            showSection('strategies');
            // Inside the dialog a press elsewhere does not reach the picker's own outside-press check.
            setupBody.addEventListener('pointerdown', (e) => {
                if (openPop?.open && !openPop.trigger.contains(e.target as Node)) openPop.hide();
            });
            let setupDialog: Dialog | null = null;
            let setupRunBtn: ReturnType<typeof createButton> | null = null;

            /** Put the settings back as they were when the dialog opened. */
            const revertSetup = (snapshot: string) => restoreSettings(JSON.parse(snapshot) as Settings);

            /** Every chart tab has its own panel, and all of them save to one key: take what another saved last, keeping this view's tab and ranking. */
            const reloadSettings = () => {
                const latest = loadSettings();
                latest.tab = settings.tab;
                latest.rankBy = settings.rankBy;
                if (JSON.stringify(latest) !== JSON.stringify(settings)) restoreSettings(latest);
            };

            const restoreSettings = (before: Settings) => {
                for (const key of Object.keys(settings) as Array<keyof Settings>) if (!(key in before)) delete (settings as Partial<Settings>)[key];
                Object.assign(settings, before);
                save();
                renderRange();
                renderMarket();
                renderProps();
                renderOos();
                renderPicker();
                renderSweep(true);
                loadSchema();
                renderCompare();
                showPage();
                syncStatus();
            };

            const openSetup = (at?: SetupSection) => {
                if (setupDialog) return;
                reloadSettings();
                if (at) showSection(at);
                const snapshot = JSON.stringify(settings);
                let keep = false;
                const close = (keepEdits: boolean, thenRun = false) => {
                    keep = keepEdits;
                    setupDialog?.hide();
                    if (thenRun) void run();
                };
                const runNow = createButton({ text: 'Save & run', icon: 'desktop-backtest-play', size: 'sm', onClick: () => close(true, true) });
                setupRunBtn = runNow;
                const dialog = new Dialog({
                    host: ctx.host,
                    title: 'Backtest setup',
                    // A modal machine locks pointer events on the body, so the symbol and select lists portaled out of it would not take clicks.
                    modal: false,
                    dimBackdrop: true,
                    flush: true,
                    className: 'zb-setup-dialog',
                    content: (box) => box.append(setupBody),
                    footer: (foot) => {
                        foot.classList.add('zb-setup-foot');
                        foot.append(
                            setupCount,
                            createButton({ text: 'Cancel', variant: 'ghost', size: 'sm', onClick: () => close(false) }).el,
                            createButton({ text: 'Save', variant: 'outline', size: 'sm', onClick: () => close(true) }).el,
                            runNow.el,
                        );
                    },
                    onOpenChange: (open) => {
                        if (open) return;
                        openPop?.hide();
                        if (!keep) revertSetup(snapshot);
                        setupDialog = null;
                        setupRunBtn = null;
                        queueMicrotask(() => {
                            // Destroying a dialog releases every control inside it, and the setup body outlives this dialog.
                            setupBody.remove();
                            dialog.destroy();
                            runNow.destroy();
                        });
                    },
                });
                setupDialog = dialog;
                renderPicker();
                renderProps();
                dialog.show();
            };

            // ── Presets ─────────────────────────────────────────────────────────────────────────
            const applyPreset = (id: string, p: StrategyPreset) => {
                settings.values[id] = { inputs: { ...p.inputs } };
                save();
                renderSweep();
                renderPicker();
                syncStatus();
                setStatus(`Applied preset “${p.name}” to ${nameOf(id)}.`);
            };

            const preferChart = () => {
                const ids = pickedIds();
                if (ids.length) {
                    if (!settings.strategy || !ids.includes(settings.strategy)) settings.strategy = ids[0];
                    return;
                }
                const onChart = strategies().find((s) => chart && scriptOnChart(ctx as WidgetContext, s.id));
                const first = (onChart ?? strategies()[0])?.id;
                if (!first) return;
                settings.strategy = first;
                settings.strategies = [first];
                settings.slots = colorSlots(settings.strategies, settings.slots);
            };

            const presetLine = (p: StrategyPreset): string => {
                const sc = p.score;
                if (!sc) return 'Saved inputs';
                const head = `${displaySymbol(sc.symbol)} ${tfLabel(sc.timeframe)} · ${fmtSignedPct(sc.netPct)}`;
                const split = sc.isPct !== undefined && sc.oosPct !== undefined ? ` · IS ${fmtSignedPct(sc.isPct)} → OOS ${fmtSignedPct(sc.oosPct)}` : '';
                const check = sc.holds === undefined ? '' : sc.holds ? ' · holds up' : ' · did not hold up';
                return `${head}${split}${check}`;
            };

            const openPresets = (anchor: HTMLElement, id: string) => {
                togglePopover(anchor, 'zb-pop zb-preset-pop', (box, pop) => {
                    const s = scriptStore.get(id);
                    if (!s) {
                        box.append(el('div', 'zb-pop-empty', 'Pick a strategy first.'));
                        return;
                    }
                    const list = el('div', 'zb-preset-list');
                    const fill = () => {
                        const presets = listPresets(s.id);
                        list.replaceChildren(
                            ...(presets.length
                                ? presets.map((p) => {
                                      const apply = el('button', { type: 'button', className: 'zb-link-btn', textContent: 'Apply' });
                                      apply.addEventListener('click', () => {
                                          applyPreset(s.id, p);
                                          pop.hide();
                                      });
                                      const del = el('button', { type: 'button', className: 'zb-chip-x', ariaLabel: `Delete preset ${p.name}`, textContent: '✕' });
                                      del.addEventListener('click', () => {
                                          deletePreset(s.id, p.id);
                                          fill();
                                          renderPicker();
                                      });
                                      return el('div', 'zb-preset-item', el('b', '', p.name), apply, del, el('small', '', presetLine(p)));
                                  })
                                : [el('div', 'zb-pop-empty', 'No presets yet. Save the current inputs, or a sweep row with ☆.')]),
                        );
                    };
                    fill();
                    const saveBtn = el('button', { type: 'button', className: 'zb-link-btn', textContent: '+ Save current inputs…' });
                    saveBtn.addEventListener('click', () => {
                        pop.hide();
                        openSavePreset(s.id, null);
                    });
                    box.append(el('div', 'zb-pop-top', el('span', 'zb-pop-title', `Presets · ${s.name || 'Untitled strategy'}`)), list, saveBtn);
                });
            };

            /** Save a strategy's current inputs, or a run's (with its score), as a named preset. */
            const openSavePreset = (id: string, r: MarketRun | null) => {
                const script = scriptStore.get(id);
                if (!script) return;
                const res = results.get(id);
                const inputs: Values = r ? { ...r.inputs } : { ...valuesOf(id).inputs };
                const keys = r && res ? res.sweptKeys : Object.keys(inputs);
                const title = (k: string) => (res?.inputsSchema ?? schemaOf(id)).find((i) => i.key === k)?.title || k;
                const shown = keys.filter((k) => inputs[k] !== undefined);
                const defaultName = r
                    ? `${displaySymbol(r.symbol)} ${tfLabel(r.timeframe)}${shown.length ? ` · ${shown.slice(0, 3).map((k) => `${title(k)} ${valueText(inputs[k]!)}`).join(', ')}` : ''}`
                    : `${script.name || 'Strategy'} · ${new Date().toLocaleDateString('en-US', { day: 'numeric', month: 'short' })}`;
                const nameInput = el('input', { type: 'text', value: defaultName.slice(0, 80), ariaLabel: 'Preset name' });
                let score: PresetScore | undefined;
                const body: Node[] = [el('label', 'zb-field', el('span', '', 'Name'), nameInput)];
                if (shown.length) body.push(el('div', 'zb-preset-chips', ...shown.map((k) => el('span', '', `${title(k)} ${valueText(inputs[k]!)}`))));
                if (r && res) {
                    const cap = res.context.props.capital;
                    const f = r.figures;
                    const check = checkOf(r, res);
                    score = {
                        symbol: r.symbol,
                        timeframe: r.timeframe,
                        netPct: (f.net / cap) * 100,
                        ...(f.split ? { isPct: (f.split.is.net / cap) * 100, oosPct: (f.split.oos.net / cap) * 100 } : {}),
                        ...(check ? { holds: check.cut === null } : {}),
                        profitFactor: f.profitFactor,
                        drawdownPct: (f.maxDrawdown / cap) * 100,
                        trades: f.trades,
                    };
                    const cell = (label: string, value: string) => el('div', 'zb-kpi-item', el('div', 'zb-kpi-lbl', label), el('div', 'zb-kpi-val', value));
                    body.push(
                        el(
                            'div',
                            'zb-score',
                            cell('Net', fmtSignedPct(score.netPct)),
                            cell('IS → OOS', score.isPct !== undefined && score.oosPct !== undefined ? `${fmtSignedPct(score.isPct)} → ${fmtSignedPct(score.oosPct)}` : '—'),
                            cell('Check', check ? (check.cut ? cutLabel(check.cut, settings.rules) : 'Holds up') : '—'),
                            cell('Profit factor', ratio(f.profitFactor)),
                            cell('Max DD', `${score.drawdownPct.toFixed(1)}%`),
                            cell('Trades', String(f.trades)),
                        ),
                    );
                }
                modal(ctx.host, `Save preset · ${script.name || 'Strategy'}`, body, {
                    text: 'Save',
                    run: () => {
                        const name = nameInput.value.trim();
                        if (!name) {
                            nameInput.focus();
                            return false;
                        }
                        savePreset(id, { name, inputs, ...(score ? { score } : {}) });
                        renderPicker();
                        setStatus(`Saved preset “${name}”.`);
                    },
                });
                requestAnimationFrame(() => nameInput.select());
            };

            /** A run's out-of-sample check, or null when the run had none. */
            const checkOf = (r: MarketRun, res: StrategyResult): SplitCheck | null => {
                const c = res.context;
                if (!r.figures.split || c.split === null) return null;
                const stats = res.splitStats.get(`${r.symbol}|${r.timeframe}`);
                const neighbors = stats ? neighborMedian(stats, res.axes, r.index, SPLIT_STRIDE) : null;
                return checkRun(r.figures.split, { is: c.split - c.from, oos: c.to - c.split }, neighbors, settings.rules);
            };

            /** Each picked strategy's best run per market, for the Compare tab. */
            const renderCompare = () => {
                const ids = compareIds();
                if (ids.length < 2) return;
                const entries: CompareEntry[] = ids.map((id) => {
                    const res = results.get(id)!;
                    const markets: CompareMarket[] = [];
                    for (const symbol of res.context.symbols) {
                        for (const tf of res.context.timeframes) {
                            const best = res.runs.find((r) => r.symbol === symbol && r.timeframe === tf);
                            const detail = best && res.bestDetails.get(best.cacheKey);
                            if (!best || !detail) continue;
                            const rep = detail.report;
                            markets.push({
                                label: `${displaySymbol(symbol)} ${tfLabel(tf)}`,
                                net: rep.stats.net,
                                trades: rep.stats.trades,
                                profitFactor: rep.stats.profitFactor,
                                drawdownPct: rep.maxDrawdownPct,
                                equity: rep.equity,
                                closed: rep.trades,
                                exits: detail.exitReasons.map(([, reason]) => reason),
                            });
                        }
                    }
                    return { id, name: res.name, slot: slotOf(id), capital: res.context.props.capital, markets };
                });
                const c = results.get(ids[0]!)!.context;
                comparePage.update(entries, { split: c.split, spans: c.split === null ? null : { is: c.split - c.from, oos: c.to - c.split }, rules: settings.rules });
            };

            /** Load one strategy's results into the tabs. */
            const showResult = (id: string) => {
                const res = results.get(id);
                if (!res) return;
                viewId = id;
                allRuns = res.runs;
                testContext = res.context;
                sweptKeys = res.sweptKeys;
                bestDetails.clear();
                for (const [k, v] of res.bestDetails) bestDetails.set(k, v);
                detailCache.clear();
                renderViewing();
                const winner = allRuns[0];
                if (winner) selectMarketRun(winner);
            };

            // ── Sweep config inputs ─────────────────────────────────────────────────────────────
            const loadSchema = () => {
                if (busy) return;
                const s = current();
                if (!s || s.source === schema.source) return;
                const known = schemaCache.get(s.source);
                if (known) {
                    schema = { source: s.source, inputs: known };
                    renderSweep(true);
                    return;
                }
                const source = s.source;
                runner
                    .schema(source)
                    .then((inputs) => {
                        schemaCache.set(source, inputs);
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
                renderOptimizeStrats();
                renderSummary();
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

                syncPropLevels();
                // While a test runs, the paths chart draws its runs as they finish (fed in `run`).
                if (!(busy && liveSim)) {
                    mcPathsChart.setData(r, mcPathStyle, mcPinnedIdx);
                    renderMcPinnedBar(mcPinnedIdx >= 0 ? r.sampledPaths[mcPinnedIdx] ?? null : null);
                }
                renderMcDistributions();

                const sRow = (name: string, m: { actual: number; median: number; p95: number }) =>
                    el('tr', '', el('td', 'zb-m', name), el('td', '', count(m.actual, 'trade')), el('td', '', count(m.median, 'trade')), el('td', '', count(m.p95, 'trade')));
                mcStreaksBody.replaceChildren(
                    sRow('Longest losing streak', r.streaks.longestLossStreak),
                    sRow('Max DD duration', r.streaks.maxDdDuration),
                    sRow('Recovery duration', r.streaks.recoveryDuration),
                );
            };

            const simulate = (trades: BacktestRunDetail['report']['analytics']['tradeDetails'], capital: number) =>
                runMonteCarlo(trades, { capital, method: mcMethod, runs: 1000, ddMultiplier: mcMult, samplePaths: 40 });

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
                mcResult = simulate(last.report.analytics.tradeDetails, last.props.capital);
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
                renderOosView();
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

                const res = viewed();
                const hasSplit = !!res && res.context.split !== null;
                const checks = new Map<MarketRun, SplitCheck | null>();
                const checkFor = (r: MarketRun): SplitCheck | null => {
                    if (!res) return null;
                    if (!checks.has(r)) checks.set(r, checkOf(r, res));
                    return checks.get(r)!;
                };
                let pool = sweepView === 'best' ? bestPerSymbol(matched) : matched;
                if (hasSplit && settings.hideOverfit) pool = pool.filter((r) => !checkFor(r)?.cut);
                const limited = sweepView !== 'best' && sweepFilter.limit > 0 && Number.isFinite(sweepFilter.limit);
                const list = limited ? pool.slice(0, sweepFilter.limit) : pool;
                void visible;
                sweepMatchCount.textContent = `${list.length} / ${matched.length} runs`;
                const resultCols = hasSplit ? ['IS', 'OOS', 'PF IS → OOS', 'Keeps', 'Max DD', 'Trades', 'Check'] : ['Net P&L', 'PF', 'Win Rate', 'Max DD', 'Trades'];
                const colCount = 3 + sweptKeys.length + resultCols.length + 1;
                const head: HTMLElement[] = [];
                if (sweptKeys.length) {
                    head.push(
                        el('tr', 'zb-grp', el('th', { colSpan: 3 }), el('th', { colSpan: sweptKeys.length }, 'Inputs'), el('th', { colSpan: resultCols.length + 1 }, hasSplit ? 'Result · ranked on in sample' : 'Result')),
                    );
                }
                head.push(
                    el(
                        'tr',
                        '',
                        el('th', '', '#'),
                        el('th', 'zb-left', 'Symbol'),
                        el('th', '', 'TF'),
                        ...sweptKeys.map((k) => el('th', '', titleOf(k))),
                        ...resultCols.map((c) => el('th', c === 'Check' ? 'zb-left' : '', c)),
                        el('th', '', ''),
                    ),
                );
                if (!list.length) {
                    sweepTableWrap.replaceChildren(
                        el('table', 'zb-tbl', el('thead', '', ...head), el('tbody', '', el('tr', '', el('td', { colSpan: colCount, className: 'zb-empty-cell' }, 'No runs match the current filters.')))),
                    );
                    return;
                }
                const pfClass = (v: number | null) => (v === null ? '' : v >= 1 ? 'zj-profit' : 'zj-loss');
                const checkCell = (c: SplitCheck | null) => {
                    if (!c) return el('td', 'zb-left zb-m', '—');
                    const badge = el('span', 'zb-check', c.cut ? cutLabel(c.cut, settings.rules) : 'Holds up');
                    badge.dataset.v = !c.cut ? 'ok' : c.cut === 'oosLoss' ? 'bad' : 'warn';
                    const td = el('td', 'zb-left', badge);
                    if (c.peak) {
                        const peak = el('span', 'zb-check', '⚠ Lone peak');
                        peak.dataset.v = 'peak';
                        peak.title = 'Its neighbors (one input one step away) made under half its in-sample result. A result this sharp may be luck.';
                        td.append(peak);
                    }
                    return td;
                };
                const bodyRows = list.map((r, idx) => {
                    const f = r.figures;
                    const star = el('button', { type: 'button', className: 'zb-star', title: 'Save these inputs as a preset', ariaLabel: 'Save as preset', textContent: '☆' });
                    star.addEventListener('click', (e) => {
                        e.stopPropagation();
                        if (viewId) openSavePreset(viewId, r);
                    });
                    let cells: HTMLElement[];
                    if (hasSplit && res && f.split) {
                        const cap = res.context.props.capital;
                        const pc = (v: number) => fmtSignedPct((v / cap) * 100);
                        const c = checkFor(r);
                        cells = [
                            el('td', toneClass(f.split.is.net), pc(f.split.is.net)),
                            el('td', toneClass(f.split.oos.net), pc(f.split.oos.net)),
                            el('td', '', el('span', pfClass(f.split.is.profitFactor), ratio(f.split.is.profitFactor)), ' → ', el('span', pfClass(f.split.oos.profitFactor), ratio(f.split.oos.profitFactor))),
                            el('td', c?.keep === null || c?.keep === undefined ? 'zb-m' : c.keep >= settings.rules.minKeep ? '' : 'zj-loss', c?.keep === null || c?.keep === undefined ? '—' : `${Math.round(c.keep * 100)}%`),
                            el('td', '', `${((f.maxDrawdown / cap) * 100).toFixed(1)}%`),
                            el('td', '', String(f.trades)),
                            checkCell(c),
                        ];
                    } else {
                        cells = [
                            el('td', toneClass(f.net), signed(f.net)),
                            el('td', pfClass(f.profitFactor), ratio(f.profitFactor)),
                            el('td', '', pct(f.winRate)),
                            el('td', f.maxDrawdown > 0 ? 'zj-loss' : '', f.maxDrawdown ? `−${money(f.maxDrawdown)}` : money(0)),
                            el('td', '', String(f.trades)),
                        ];
                    }
                    const tr = el(
                        'tr',
                        'zb-click',
                        el('td', 'zb-m', String(idx + 1)),
                        el('td', 'zb-left', el('strong', '', displaySymbol(r.symbol))),
                        el('td', '', el('span', 'zb-tf-badge', tfLabel(r.timeframe))),
                        ...sweptKeys.map((k) => el('td', '', valueText(r.inputs[k]!))),
                        ...cells,
                        el('td', '', star),
                    );
                    if (activeRun && r.cacheKey === activeRun.cacheKey) tr.dataset.selected = 'true';
                    tr.addEventListener('click', () => selectMarketRun(r));
                    return tr;
                });
                sweepTableWrap.replaceChildren(el('table', 'zb-tbl', el('thead', '', ...head), el('tbody', '', ...bodyRows)));
            };

            const renderOosView = () => {
                const res = viewed();
                const ready = !!res && res.context.split !== null && res.splitStats.size > 0 && hasSweepRuns();
                oosView.el.hidden = !ready;
                if (!ready || !res) return;
                const c = res.context;
                const cap = c.props.capital;
                const pctOf = (v: number) => (v / cap) * 100;
                const best = res.runs[0];
                const holding = res.runs.find((r) => checkOf(r, res)?.cut === null);
                oosView.update({
                    markets: [...res.splitStats].map(([key, stats]) => {
                        const cut = key.lastIndexOf('|');
                        return { label: `${displaySymbol(key.slice(0, cut))} ${tfLabel(key.slice(cut + 1))}`, stats, axes: res.axes };
                    }),
                    spans: { is: c.split! - c.from, oos: c.to - c.split! },
                    capital: cap,
                    rules: settings.rules,
                    best: best?.figures.split ? { isPct: pctOf(best.figures.split.is.net), oosPct: pctOf(best.figures.split.oos.net) } : null,
                    bestHolding: holding?.figures.split ? { isPct: pctOf(holding.figures.split.is.net), oosPct: pctOf(holding.figures.split.oos.net), profitFactor: holding.figures.split.oos.profitFactor } : null,
                    hideOverfit: settings.hideOverfit,
                });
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
                const served = servedSymbol(target.data, symbol);
                const resolved = served ? target.data.resolve(served) : null;
                const provider = resolved && target.data.providerInstance(resolved.provider);
                if (!resolved || !provider) throw new Error(`${displaySymbol(symbol)} is not on this account. Pick its symbol under Markets.`);
                const step = timeframeToMs(tf) || 60_000;
                const key = `${symbol}|${tf}|${isoDay(from)}|${isoDay(to)}`;
                const cached = barsCache.get(key);
                if (cached && Date.now() - cached.at <= BARS_FRESH_MS) return cached.list;
                const list = (await provider.getBars(resolved.ticker, tf, { from: from - WARM_UP_BARS * step, to })).filter((b) => b.time <= to);
                rememberBars(key, list);
                return list;
            };

            /** The other symbols a strategy compares against, over the same range and through the same cache. */
            const loadComparisonsFor = (inputsSchema: readonly InputSchema[], values: Record<string, InputValue>, symbol: string, tf: string, from: number, to: number) =>
                loadComparisons(comparisonKeys(inputsSchema, values), symbol, (s) => loadBarsFor(s, tf, from, to));

            const applyDetail = (r: MarketRun, detail: BacktestRunDetail, props: StrategyProps) => {
                activeRun = r;
                last = { ...detail, props, symbol: r.symbol, timeframe: r.timeframe };
                mcResult = null;
                mcPinnedIdx = -1;

                const paramSummary = sweptKeys.map((k) => `${titleOf(k)} ${valueText(r.inputs[k]!)}`).join(' · ');
                viewRun.textContent = `${displaySymbol(r.symbol)} ${tfLabel(r.timeframe)}${paramSummary ? ` · ${paramSummary}` : ''}`;
                viewRun.title = viewRun.textContent;

                tabs.setCount('trades', detail.report.stats.trades || null);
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
                void Promise.all([loadBarsFor(r.symbol, r.timeframe, r.from, r.to), loadComparisonsFor(schemaCache.get(tc.source) ?? [], r.inputs, r.symbol, r.timeframe, r.from, r.to)])
                    .then(([loaded, comparisons]) => {
                        if (reqId !== detailId || testContext !== tc) return;
                        return runner.detail({
                            source: tc.source,
                            barsKey: r.barsKey,
                            bars: loaded,
                            comparisons,
                            inputs: r.inputs,
                            spec: r.spec,
                            propValues: tc.propValues,
                            start: r.from,
                            symbol: displaySymbol(r.symbol),
                            curvePoints: CURVE_POINTS,
                            ...(tc.split === null ? {} : { split: tc.split }),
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
            const FORMATS: Array<[ExportFormat, string]> = [
                ['xlsx', 'Excel workbook (.xlsx)'],
                ['html', 'HTML report (.html)'],
                ['xml', 'SpreadsheetML (.xml)'],
            ];
            const renderExportMenu = () => {
                const ids = compareIds();
                const one = viewId ? nameOf(viewId) : 'This strategy';
                exportMenu.setItems([
                    ...(ids.length >= 2
                        ? FORMATS.map(([fmt, label]) => ({ id: `cmp-${fmt}`, label: `Comparison of ${ids.length} · ${label}` }))
                        : []),
                    ...FORMATS.map(([fmt, label], i) => ({ id: `one-${fmt}`, label: ids.length >= 2 ? `${one} only · ${label}` : label, separatorBefore: ids.length >= 2 && i === 0 })),
                ]);
            };

            const download = (filename: string, format: ExportFormat, html: () => string, xlsx: () => Uint8Array, xml: () => string) => {
                if (format === 'html') downloadExport(filename, html(), 'text/html;charset=utf-8');
                else if (format === 'xml') downloadExport(filename, xml(), 'application/xml;charset=utf-8');
                else downloadExport(filename, xlsx(), 'application/vnd.openxmlformats-officedocument.spreadsheetml.sheet');
                setStatus(`Exported ${filename}`, 'info');
            };

            /** Each picked strategy's best run on every market, and the full report of its best run overall. */
            const comparisonPayload = (): ComparisonExportPayload | null => {
                const ids = compareIds();
                if (ids.length < 2) return null;
                const first = results.get(ids[0]!)!.context;
                const payload: ComparisonExportPayload = { from: first.from, to: first.to, rows: [], reports: [] };
                for (const id of ids) {
                    const res = results.get(id)!;
                    for (const symbol of res.context.symbols) {
                        for (const tf of res.context.timeframes) {
                            const best = res.runs.find((r) => r.symbol === symbol && r.timeframe === tf);
                            if (!best) continue;
                            const check = checkOf(best, res);
                            payload.rows.push({
                                strategy: res.name,
                                symbol: displaySymbol(symbol),
                                timeframe: tfLabel(tf),
                                figures: best.figures,
                                capital: res.context.props.capital,
                                ...(check ? { check: check.cut ? cutLabel(check.cut, settings.rules) : 'Holds up' } : {}),
                            });
                        }
                    }
                    const top = res.runs[0];
                    const detail = top && res.bestDetails.get(top.cacheKey);
                    if (!top || !detail) continue;
                    payload.reports.push({
                        strategyName: res.name,
                        symbol: displaySymbol(top.symbol),
                        timeframe: tfLabel(top.timeframe),
                        from: top.first,
                        to: top.to,
                        report: detail.report,
                        props: res.context.props,
                        costs: detail.costs,
                        inputs: top.inputs,
                        sweptKeys: res.sweptKeys,
                    });
                }
                return payload;
            };

            const runExport = (id: string) => {
                const [scope, format] = id.split('-') as ['cmp' | 'one', ExportFormat];
                if (scope === 'cmp') {
                    const c = comparisonPayload();
                    if (c) download(comparisonFilename(c, format), format, () => exportComparisonHtml(c), () => exportComparisonXlsx(c), () => exportComparisonXml(c));
                    return;
                }
                if (!last || !activeRun) return;
                const { matched } = hasSweepRuns() ? filterAndRankSweepRuns(allRuns, sweepFilter) : { matched: [] };
                const payload: BacktestExportPayload = {
                    strategyName: (viewId ? results.get(viewId)?.name : undefined) ?? current()?.name ?? 'Strategy',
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
                download(exportFilename(payload, format), format, () => exportBacktestHtml(payload), () => exportBacktestXlsx(payload), () => exportBacktestXml(payload));
            };

            const stopLiveTimers = () => {
                if (liveRefreshTimer !== null) {
                    clearInterval(liveRefreshTimer);
                    liveRefreshTimer = null;
                }
            };

            /** What the run works on now; the progress line shows it at its next refresh. */
            const setLiveLabel = (label: string) => {
                progress.label = `${runningName ? `${runningName} · ` : ''}${label}`;
                renderProgress();
            };

            const startLiveTimers = () => {
                stopLiveTimers();
                renderProgress();
                liveRefreshTimer = setInterval(() => {
                    if (!busy) return;
                    renderProgress();
                    if (liveSim) renderLiveSimulation(false);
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

            /** Sweep one strategy over every market; null when a newer run took over. */
            const runStrategy = async (
                script: NonNullable<ReturnType<typeof scriptStore.get>>,
                syms: string[],
                tfs: string[],
                from: number,
                to: number,
                split: number | undefined,
                fresh: () => boolean,
                setup: RunSetup,
            ): Promise<StrategyResult | null> => {
                let inputsSchema = schemaCache.get(script.source);
                if (!inputsSchema) {
                    inputsSchema = await runner.schema(script.source);
                    if (!fresh()) return null;
                    schemaCache.set(script.source, inputsSchema);
                }
                if (script.id === settings.strategy && schema.source !== script.source) {
                    schema = { source: script.source, inputs: inputsSchema };
                    renderSweep(true);
                }
                const axes = sweptAxes(script.id, setup.sweep[script.id]);
                const totalMarkets = syms.length * tfs.length;
                const inputs = setup.values[script.id]?.inputs ?? {};
                const propValues = setup.props;
                const base = { ...Object.fromEntries(inputsSchema.map((i) => [i.key, i.defval])), ...inputs };

                const runs: MarketRun[] = [];
                const details = new Map<string, BacktestRunDetail>();
                const splitStats = new Map<string, Float64Array>();
                let resolvedProps: StrategyProps | null = null;
                let totalTested = 0;
                let firstErr: string | undefined;
                const notes: string[] = [];
                let shortHistory = false;

                for (const symbol of syms) {
                    const symLabel = displaySymbol(symbol);
                    let spec: PaperSpec | undefined;

                    for (const tf of tfs) {
                        const marketStart = progress.done;
                        try {
                            const barsKey = `${symbol}|${tf}|${isoDay(from)}|${isoDay(to)}`;
                            if (!barsCache.has(barsKey) || Date.now() - barsCache.get(barsKey)!.at > BARS_FRESH_MS) {
                                setLiveLabel(`loading ${symLabel} ${tfLabel(tf)} bars`);
                            }
                            const loaded = await loadBarsFor(symbol, tf, from, to);
                            if (!fresh()) return null;
                            const traded = loaded.filter((b) => b.time >= from).length;
                            if (!traded) throw new Error(`No ${symLabel} bars between ${shortDate(from)} and ${shortDate(to)}.`);
                            if (loaded[0]!.time > from) {
                                shortHistory = true;
                                notes.push(`${symLabel} ${tfLabel(tf)}: history starts ${shortDate(loaded[0]!.time)}, after ${shortDate(from)}.`);
                            }
                            const comparisons = await loadComparisonsFor(inputsSchema, base, symbol, tf, from, to);
                            if (!fresh()) return null;
                            const workerKey = barsKey + comparisonTag(comparisons);

                            spec ??= (await specOf?.(symbol).catch(() => undefined)) ?? fallbackSpec(symLabel, loaded);
                            if (!fresh()) return null;

                            setLiveLabel(`${symLabel} ${tfLabel(tf)}`);

                            const res = await runner.sweep(
                                {
                                    source: script.source,
                                    name: script.name,
                                    barsKey: workerKey,
                                    bars: loaded,
                                    comparisons,
                                    base,
                                    axes,
                                    topK: TOP_K_PER_METRIC,
                                    spec,
                                    propValues,
                                    start: from,
                                    symbol: symLabel,
                                    rankBy: settings.rankBy,
                                    curvePoints: CURVE_POINTS,
                                    ...(split === undefined ? {} : { split }),
                                },
                                (doneCount, _totalCount, _workers, batch) => {
                                    if (!fresh()) return;
                                    progress.done = marketStart + doneCount;
                                    if (!batch || !liveSim) return;
                                    liveSim.add(batch);
                                    if (batch.curves?.length) mcPathsChart.addRuns(batch.curves);
                                },
                            );
                            if (!fresh()) return null;

                            totalTested += res.totalTested;
                            progress.done = marketStart + sweepCount(axes);
                            resolvedProps = res.props;
                            liveCapital = res.props.capital;
                            syncPropLevels();
                            if (res.splitStats) splitStats.set(`${symbol}|${tf}`, res.splitStats);

                            const first = Math.max(from, loaded[0]!.time);
                            const tfRuns: MarketRun[] = res.runs.map((r) => ({
                                ...r,
                                symbol,
                                timeframe: tf,
                                cacheKey: `${symbol}|${tf}|${r.index}`,
                                barsKey: workerKey,
                                from,
                                to,
                                first,
                                traded,
                                spec: spec!,
                            }));
                            runs.push(...retainTopRuns(tfRuns, (r) => r.figures, TOP_K_PER_METRIC));
                            if (res.detail) {
                                const { index, ...detail } = res.detail;
                                details.set(`${symbol}|${tf}|${index}`, detail);
                            }
                        } catch (err) {
                            if (!fresh() || err instanceof BacktestCancelledError) return null;
                            progress.done = marketStart + sweepCount(axes);
                            if (totalMarkets === 1) throw err;
                            const message = err instanceof Error ? err.message : String(err);
                            firstErr ??= message;
                            notes.push(`${symLabel} ${tfLabel(tf)}: ${message}`);
                        }
                    }
                }
                if (!resolvedProps || !runs.length) throw new Error(firstErr ?? 'No backtest runs completed.');
                const settingsNote = Object.keys(inputs).length || Object.keys(propValues).length ? '' : ' · default inputs';
                return {
                    id: script.id,
                    name: script.name || 'Untitled strategy',
                    context: { source: script.source, propValues, props: resolvedProps, settingsNote, symbols: [...syms], timeframes: [...tfs], totalTested, from, to, split: split ?? null },
                    runs: rankRuns(runs, (r) => r.figures, settings.rankBy),
                    bestDetails: details,
                    sweptKeys: axes.map((x) => x.key),
                    axes,
                    inputsSchema,
                    splitStats,
                    notes,
                    shortHistory,
                };
            };

            const run = async () => {
                const target = chart;
                const ids = pickedIds();
                const id = (runId += 1);
                detailId += 1;
                const fresh = () => id === runId;
                if (!ids.length || !target) {
                    syncStatus();
                    return;
                }
                // Symbols saved on another account run as this account names them, and the list keeps the new names.
                const syms = targetSymbols().map((s) => servedSymbol(target.data, s) ?? s);
                if (settings.symbols.length && syms.some((s, i) => s !== settings.symbols[i])) {
                    settings.symbols = [...new Set(syms)];
                    save();
                    renderMarket();
                }
                const tfs = targetTimeframes();
                if (!syms.length || !tfs.length) {
                    syncStatus();
                    return;
                }

                busy = true;
                Object.assign(progress, { done: 0, total: totalRunCount(), startedAt: Date.now(), label: '' });
                liveSim = createLiveSimulation();
                mcPathsChart.startLive();
                liveCapital = last?.props.capital ?? 100_000;
                syncPropLevels();
                mcPinnedIdx = -1;
                renderAction();

                // Open Simulation at once so its charts stream in live every 0.5 s.
                settings.tab = 'simulation';
                tabs.setValue('simulation');
                save();
                startLiveTimers();
                renderLiveSimulation(true);
                showPage();

                try {
                    const { from, to } = range();
                    const split = settings.oos.on ? splitTime(from, to, settings.oos.pct) : undefined;
                    const configKey = currentConfigKey();
                    // Setup stays open to edits during a run: every strategy tests what was set when Run was pressed.
                    const setup = structuredClone({ values: settings.values, props: settings.props, sweep: settings.sweep });
                    const next = new Map<string, StrategyResult>();
                    const failed: string[] = [];
                    let totalTested = 0;

                    for (const [n, sid] of ids.entries()) {
                        const script = scriptStore.get(sid);
                        if (!script) continue;
                        if (n > 0) {
                            // Each strategy streams its own paths: one cloud never mixes two strategies.
                            liveSim = createLiveSimulation();
                            mcPathsChart.startLive();
                        }
                        runningName = ids.length > 1 ? script.name || 'Untitled strategy' : '';
                        try {
                            const res = await runStrategy(script, syms, tfs, from, to, split, fresh, setup);
                            if (!res || !fresh()) return;
                            next.set(sid, res);
                            totalTested += res.context.totalTested;
                        } catch (err) {
                            if (!fresh() || err instanceof BacktestCancelledError) return;
                            if (ids.length === 1) throw err;
                            failed.push(`${script.name || 'Untitled strategy'}: ${err instanceof Error ? err.message : String(err)}`);
                        }
                    }
                    runningName = '';
                    if (!fresh()) return;
                    if (!next.size) throw new Error(failed[0] ?? 'No backtest runs completed.');

                    results.clear();
                    for (const [k, v] of next) results.set(k, v);
                    testedKey = configKey;
                    const show = viewId && results.has(viewId) ? viewId : settings.strategy && results.has(settings.strategy) ? settings.strategy : [...results.keys()][0]!;

                    sweepFilter.symbols = sweepFilter.symbols.filter((s) => syms.includes(s));
                    sweepFilter.timeframes = sweepFilter.timeframes.filter((t) => tfs.includes(t));
                    sweepFilter.rankBy = settings.rankBy;
                    fRankSelect.value = settings.rankBy;

                    const shown = results.get(show)!;
                    const winnerDetail = shown.runs[0] ? shown.bestDetails.get(shown.runs[0].cacheKey) : undefined;
                    const refused = winnerDetail?.refused.length ? ` · ${count(winnerDetail.refused.length, 'order')} refused` : '';
                    const clock = new Date().toLocaleTimeString('en-GB', { hour: '2-digit', minute: '2-digit' });
                    const strategiesNote = results.size > 1 ? ` · ${count(results.size, 'strategy').replace('strategys', 'strategies')}` : '';
                    const failedNote = failed.length ? ` · ${failed.length} failed` : '';
                    const notes = [...next.values()].flatMap((r) => r.notes);
                    // MetaTrader 5 serves at most its "Max bars in chart" bars of each timeframe.
                    if ([...next.values()].some((r) => r.shortHistory)) notes.push('MetaTrader 5 keeps at most "Max bars in chart" bars of each timeframe: raise it under Tools > Options > Charts, then restart the terminal, for longer history.');
                    const notesNote = notes.length ? ` · ${count(notes.length, 'note')}` : '';
                    const took = Date.now() - progress.startedAt;
                    testedStatus = {
                        text: `Done${strategiesNote}${totalTested > 1 ? ` · ${count(totalTested, 'run')}` : ''} in ${took < 60_000 ? `${Math.max(1, Math.round(took / 1000))} s` : `${Math.round(took / 60_000)} min`} · ${clock}${refused}${failedNote}${notesNote}`,
                        kind: refused || failed.length ? 'error' : notes.length ? 'warn' : 'info',
                        ...(failed.length || notes.length ? { detail: [...failed, ...notes].join('\n') } : {}),
                    };

                    stopLiveTimers();
                    busy = false;
                    liveSim = null;
                    setStatus(testedStatus.text, testedStatus.kind, testedStatus.detail);
                    if (compareIds().length >= 2) {
                        settings.tab = 'compare';
                        tabs.setValue('compare');
                        save();
                    }
                    viewId = null;
                    showResult(show);
                    renderCompare();
                    renderPicker();
                } catch (err) {
                    if (fresh() && !(err instanceof BacktestCancelledError)) {
                        setStatus(err instanceof Error ? err.message : String(err), 'error');
                    }
                } finally {
                    if (fresh()) {
                        runningName = '';
                        stopLiveTimers();
                        busy = false;
                        liveSim = null;
                        renderAction();
                        loadSchema();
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
            renderRange();
            renderProps();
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
                    reloadSettings();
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
                    results.clear();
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
                    setupDialog?.destroy();
                    viewMenu.destroy();
                    exportMenu.destroy();
                    ownSize.destroy();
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
                    comparePage.destroy();
                    oosView.destroy();
                    oosSwitch.destroy();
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
