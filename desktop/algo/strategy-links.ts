/**
 * The Strategies canvas: the charts and strategy cards on it, the links between them (a link is
 * one live run of a strategy on a chart's symbol and timeframe), and the sizing they share. The
 * live runner owns which links trade; this keeps everything else, paused links included.
 */
import type { InputValue } from '../../src/plugin';
import { createEmitter } from '../lib/emitter';
import { readJson, writeJson } from '../lib/storage';
import { MAGIC_FROM, type LiveSizing, type LiveStrategy } from './runner';

export interface ChartNode {
    id: string;
    /** As the chart names it, such as mt5:EURUSDc. */
    symbol: string;
    timeframe: string;
    /** The layout preset whose look the chart wears. */
    preset?: string;
    x: number;
    y: number;
    /** The chart's plot size, when the user resized it. */
    w?: number;
    h?: number;
    /** The chart's own settings (its renderer config), when the user changed them. */
    look?: Record<string, unknown>;
}

export interface StrategyNode {
    /** The saved script's id. */
    id: string;
    x: number;
    y: number;
    /** The card's size, when the user resized it; the height is a minimum, the content can grow it. */
    w?: number;
    h?: number;
}

export interface Link {
    /** Also the live run's key. */
    id: string;
    strategyId: string;
    chartId: string;
    magic: number;
    inputs: Record<string, InputValue>;
    /** Null: the canvas's shared sizing. */
    sizing: LiveSizing | null;
    /** Why the runner stopped it on its own, until it runs again. */
    stopped?: string;
}

export interface Canvas {
    charts: ChartNode[];
    strategies: StrategyNode[];
    links: Link[];
    shared: LiveSizing;
    view: { x: number; y: number; zoom: number };
}

/** A strategy a saved chart layout carried, before strategies left the charts. */
export interface ChartStrategy {
    scriptId: string;
    symbol: string;
    timeframe: string;
    inputs: Record<string, InputValue>;
}

export const DEFAULT_SHARED: LiveSizing = { size: 0.1, sizing: 'lots', pyramiding: 1, fromScript: true };
const STORE_KEY = 'zentra.strategies';
/** Where new nodes go: charts in one column, strategy cards in the next. */
export const CHART_X = 40;
export const STRATEGY_X = 480;
const GAP = 40;
const CHART_H = 300;
const STRATEGY_H = 110;
/** The size a chart's plot may take. */
export const PLOT_LIMITS = { minW: 260, maxW: 1200, minH: 120, maxH: 800 } as const;
export const CARD_LIMITS = { minW: 180, maxW: 600, minH: 80, maxH: 600 } as const;
const clamp = (v: number, lo: number, hi: number): number => Math.min(hi, Math.max(lo, v));

export const emptyCanvas = (): Canvas => ({ charts: [], strategies: [], links: [], shared: { ...DEFAULT_SHARED }, view: { x: 0, y: 0, zoom: 1 } });

const isObj = (v: unknown): v is Record<string, unknown> => !!v && typeof v === 'object' && !Array.isArray(v);
const num = (v: unknown, fallback: number): number => (typeof v === 'number' && Number.isFinite(v) ? v : fallback);
const SIZINGS = new Set(['lots', 'equity', 'risk']);

function readSizing(v: unknown): LiveSizing | null {
    if (!isObj(v)) return null;
    return {
        size: Math.max(0, num(v.size, DEFAULT_SHARED.size)),
        sizing: SIZINGS.has(v.sizing as string) ? (v.sizing as LiveSizing['sizing']) : 'lots',
        pyramiding: Math.min(50, Math.max(1, Math.floor(num(v.pyramiding, 1)))),
        fromScript: v.fromScript !== false,
    };
}

/** A saved canvas, each part that is missing or malformed dropped or at its default. */
export function readCanvas(raw: unknown): Canvas {
    const c = emptyCanvas();
    if (!isObj(raw)) return c;
    const list = (v: unknown): Record<string, unknown>[] => (Array.isArray(v) ? v.filter(isObj) : []);
    c.charts = list(raw.charts)
        .filter((n) => typeof n.id === 'string' && typeof n.symbol === 'string' && typeof n.timeframe === 'string')
        .map((n) => ({
            id: n.id as string,
            symbol: n.symbol as string,
            timeframe: n.timeframe as string,
            ...(typeof n.preset === 'string' ? { preset: n.preset } : {}),
            x: num(n.x, CHART_X),
            y: num(n.y, 0),
            ...(typeof n.w === 'number' && typeof n.h === 'number'
                ? { w: clamp(n.w, PLOT_LIMITS.minW, PLOT_LIMITS.maxW), h: clamp(n.h, PLOT_LIMITS.minH, PLOT_LIMITS.maxH) }
                : {}),
            ...(isObj(n.look) ? { look: n.look } : {}),
        }));
    c.strategies = list(raw.strategies)
        .filter((n) => typeof n.id === 'string')
        .map((n) => ({
            id: n.id as string,
            x: num(n.x, STRATEGY_X),
            y: num(n.y, 0),
            ...(typeof n.w === 'number' && typeof n.h === 'number'
                ? { w: clamp(n.w, CARD_LIMITS.minW, CARD_LIMITS.maxW), h: clamp(n.h, CARD_LIMITS.minH, CARD_LIMITS.maxH) }
                : {}),
        }));
    const chartIds = new Set(c.charts.map((n) => n.id));
    const strategyIds = new Set(c.strategies.map((n) => n.id));
    const linked = new Set<string>();
    c.links = list(raw.links)
        .filter((l) => typeof l.id === 'string' && typeof l.magic === 'number' && strategyIds.has(l.strategyId as string) && chartIds.has(l.chartId as string))
        .filter((l) => {
            const pair = `${l.strategyId as string} ${l.chartId as string}`;
            return !linked.has(pair) && !!linked.add(pair);
        })
        .map((l) => ({
            id: l.id as string,
            strategyId: l.strategyId as string,
            chartId: l.chartId as string,
            magic: l.magic as number,
            inputs: isObj(l.inputs) ? (l.inputs as Link['inputs']) : {},
            sizing: readSizing(l.sizing),
            ...(typeof l.stopped === 'string' ? { stopped: l.stopped } : {}),
        }));
    c.shared = readSizing(raw.shared) ?? c.shared;
    if (isObj(raw.view)) c.view = { x: num(raw.view.x, 0), y: num(raw.view.y, 0), zoom: Math.min(2, Math.max(0.25, num(raw.view.zoom, 1))) };
    return c;
}

/** Whether a line from `strategyId` to `chartId` may be drawn: both exist and they are not linked yet. */
export const canLink = (c: Canvas, strategyId: string, chartId: string): boolean =>
    c.strategies.some((s) => s.id === strategyId) &&
    c.charts.some((n) => n.id === chartId) &&
    !c.links.some((l) => l.chartId === chartId && l.strategyId === strategyId);

/** The links a chart runs, in the order they were made. */
export const linksOfChart = (c: Canvas, chartId: string): Link[] => c.links.filter((l) => l.chartId === chartId);

/** `at`, moved down until a box of `w` by `h` there overlaps none of `boxes`. */
export function clearSpot(
    boxes: readonly { x: number; y: number; w: number; h: number }[],
    at: { x: number; y: number },
    w: number,
    h: number,
): { x: number; y: number } {
    const spot = { ...at };
    const hit = () => boxes.find((b) => spot.x < b.x + b.w && b.x < spot.x + w && spot.y < b.y + b.h && b.y < spot.y + h);
    for (let box = hit(); box; box = hit()) spot.y = box.y + box.h + 16;
    return spot;
}

export const effectiveSizing = (c: Canvas, link: Link): LiveSizing => link.sizing ?? c.shared;

/** A magic number no link and no other run holds. */
export function freeMagic(c: Canvas, taken: readonly number[] = []): number {
    const used = new Set([...c.links.map((l) => l.magic), ...taken]);
    let magic = MAGIC_FROM;
    while (used.has(magic)) magic += 1;
    return magic;
}

/** The y below the last node of a column. */
const nextY = (nodes: readonly { y: number }[], height: number): number => nodes.reduce((y, n) => Math.max(y, n.y + height + GAP), GAP);

let seq = 0;
export const newId = (prefix: string): string => `${prefix}${Date.now().toString(36)}${(seq += 1).toString(36)}`;

/** Add a chart of `symbol` and `timeframe`, at `at` or under the others. Returns its node. */
export function addChart(c: Canvas, symbol: string, timeframe: string, at?: { x: number; y: number }): ChartNode {
    const node: ChartNode = { id: newId('c'), symbol, timeframe, x: at?.x ?? CHART_X, y: at?.y ?? nextY(c.charts, CHART_H) };
    c.charts.push(node);
    return node;
}

/** Add the card of strategy `id` unless it is there. Returns its node. */
export function addStrategy(c: Canvas, id: string, at?: { x: number; y: number }): StrategyNode {
    const known = c.strategies.find((s) => s.id === id);
    if (known) return known;
    const node: StrategyNode = { id, x: at?.x ?? STRATEGY_X, y: at?.y ?? nextY(c.strategies, STRATEGY_H) };
    c.strategies.push(node);
    return node;
}

/** Remove a chart or a strategy card and its links. Returns the removed links, whose runs must stop. */
export function removeNode(c: Canvas, kind: 'chart' | 'strategy', id: string): Link[] {
    const gone = c.links.filter((l) => (kind === 'chart' ? l.chartId : l.strategyId) === id);
    c.links = c.links.filter((l) => !gone.includes(l));
    if (kind === 'chart') c.charts = c.charts.filter((n) => n.id !== id);
    else c.strategies = c.strategies.filter((n) => n.id !== id);
    return gone;
}

const bare = (symbol: string): string => symbol.replace(/^[^:]*:/, '');

/** A chart of `symbol` and `timeframe` that does not run `strategyId`, or a new one. */
function freeChart(c: Canvas, symbol: string, timeframe: string, strategyId: string): ChartNode {
    return (
        c.charts.find((n) => bare(n.symbol) === bare(symbol) && n.timeframe === timeframe && canLink(c, strategyId, n.id)) ??
        addChart(c, symbol.includes(':') ? symbol : `mt5:${symbol}`, timeframe)
    );
}

/**
 * Bring what ran before the canvas onto it: each live run without a link becomes one under the
 * run's key and magic, and each strategy a saved chart layout carried becomes a paused link,
 * unless that strategy already trades a chart of that market.
 */
export function migrate(c: Canvas, runs: readonly LiveStrategy[], chartStrategies: readonly ChartStrategy[] = []): boolean {
    let changed = false;
    for (const run of runs) {
        if (c.links.some((l) => l.id === run.key)) continue;
        addStrategy(c, run.id);
        const chart = freeChart(c, run.symbol, run.timeframe, run.id);
        c.links.push({ id: run.key, strategyId: run.id, chartId: chart.id, magic: run.magic, inputs: { ...run.inputs }, sizing: run.sizing ?? null });
        changed = true;
    }
    for (const s of chartStrategies) {
        const trades = c.links.some((l) => {
            const n = c.charts.find((x) => x.id === l.chartId);
            return l.strategyId === s.scriptId && n && bare(n.symbol) === bare(s.symbol) && n.timeframe === s.timeframe;
        });
        if (trades) continue;
        addStrategy(c, s.scriptId);
        const chart = freeChart(c, s.symbol, s.timeframe, s.scriptId);
        c.links.push({
            id: newId('l'),
            strategyId: s.scriptId,
            chartId: chart.id,
            magic: freeMagic(
                c,
                runs.map((r) => r.magic),
            ),
            inputs: { ...s.inputs },
            sizing: null,
        });
        changed = true;
    }
    return changed;
}

/** The one canvas every Strategies panel of the window shows. */
export function createCanvasStore() {
    let canvas = readCanvas(readJson(STORE_KEY));
    const changes = createEmitter<[]>();
    return {
        get: (): Canvas => canvas,
        /** Change the canvas in `fn`, then save it and tell every panel. */
        update(fn: (c: Canvas) => void): void {
            fn(canvas);
            writeJson(STORE_KEY, canvas);
            changes.emit();
        },
        /** Replace the canvas (tests). */
        reset(next: Canvas = emptyCanvas()): void {
            canvas = next;
            changes.emit();
        },
        on: changes.on,
    };
}

export const canvasStore = createCanvasStore();
