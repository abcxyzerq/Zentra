import type {
    ContextSelect,
    DrawingBox,
    DrawingLabel,
    EngineContextSnapshot,
    ExecutionHandlers,
    ExecutionRequest,
    ExecutionSession,
    IndicatorModel,
    InputValue,
    LineLikeSeries,
    OHLCV,
    PreparedScript,
    ScriptingEngine,
} from '../../../src/plugin';
import { ACCENT, CATEGORICAL, stableSeriesId } from '../../../src/plugin';
import type { ComparisonBars, ScriptResult } from './runtime';
import { comparisonKeys, loadComparisons } from './comparison';
import type { ScriptRequest } from './worker';
import type { PaperSpec } from '../../replay/paper';
import { runBacktest, type BacktestResult } from '../../algo/backtest';
import { strategyPropSchema, strategyProps } from '../../algo/properties';

/** The trading details a strategy backtests with; undefined when the terminal has none. */
export type SpecLookup = (symbol: string) => Promise<PaperSpec | undefined>;

/**
 * Stand-in details when the terminal cannot give a symbol's: the price's decimals, and a
 * standard forex lot (100 000 units), no spread.
 * shortcut: wrong money values for indices, metals and crypto; only used while MT5 is not connected.
 */
export function fallbackSpec(symbol: string, bars: readonly OHLCV[]): PaperSpec {
    const decimals = Math.min(8, Math.max(0, ...bars.slice(-50).map((b) => (String(b.close).split('.')[1] ?? '').length)));
    const tickSize = 10 ** -decimals;
    return { symbol, digits: decimals, tickSize, tickValueProfit: tickSize * 100_000, tickValueLoss: tickSize * 100_000, volumeMin: 0.01, volumeMax: 100, volumeStep: 0.01, currencyProfit: 'USD', spread: 0 };
}

export const SCRIPT_LANGUAGE = 'js';

/** How long one run may take before its worker is replaced. */
const RUN_TIMEOUT_MS = 5000;

const LABEL_STYLE = { up: 'label_up', down: 'label_down', left: 'label_left', right: 'label_right', none: 'none' } as const;

/** The script's boxes and labels, anchored to bar times so they stay on their candles. */
function drawingsOf(instanceId: string, bars: readonly OHLCV[], out: ScriptResult): { boxes: DrawingBox[]; labels: DrawingLabel[] } {
    const timeAt = (i: number): number => bars[Math.max(0, Math.min(bars.length - 1, i))]?.time ?? 0;
    const boxes = out.boxes.map((b, n): DrawingBox => ({
        id: `${instanceId}.box${n}`,
        paneId: '',
        xloc: 'bar_time',
        left: timeAt(b.left),
        right: timeAt(b.right),
        top: b.top,
        bottom: b.bottom,
        extend: 'none',
        bgColor: b.color,
        ...(b.border ? { borderColor: b.border } : {}),
        borderWidth: 1,
        borderStyle: 'solid',
        ...(b.text ? { text: b.text } : {}),
        ...(b.textColor ? { textColor: b.textColor } : {}),
        textSize: 'tiny',
        hAlign: 'right',
        vAlign: 'center',
        wrap: false,
        fontFamily: 'default',
        bold: false,
        italic: false,
    }));
    const labels = out.labels.map((l, n): DrawingLabel => ({
        id: `${instanceId}.label${n}`,
        paneId: '',
        xloc: 'bar_time',
        x: timeAt(l.bar),
        y: l.price,
        yloc: 'price',
        text: l.text,
        style: LABEL_STYLE[l.style],
        ...(l.color ? { color: l.color } : { noFill: true }),
        ...(l.textColor ? { textColor: l.textColor } : {}),
        size: l.size,
        textAlign: 'center',
        fontFamily: 'default',
    }));
    return { boxes, labels };
}

interface Token {
    source: string;
    instanceId: string;
}

/**
 * One worker per chart, one run at a time. A run that overstays {@link RUN_TIMEOUT_MS}
 * terminates the worker; the next run starts a fresh one.
 */
export function createScriptRunner() {
    let worker: Worker | null = null;
    let nextId = 0;
    let queue: Promise<unknown> = Promise.resolve();
    const once = (source: string, bars: OHLCV[], inputs: Record<string, InputValue>, tolerant: boolean, comparisons?: ComparisonBars) =>
        new Promise<ScriptResult>((resolve, reject) => {
            worker ??= new Worker(new URL('./worker.ts', import.meta.url), { type: 'module' });
            const w = worker;
            const id = (nextId += 1);
            const timer = setTimeout(() => {
                w.terminate();
                if (worker === w) worker = null;
                reject(new Error(`The script ran longer than ${RUN_TIMEOUT_MS / 1000} s and was stopped. Look for an endless loop.`));
            }, RUN_TIMEOUT_MS);
            w.onmessage = (event: MessageEvent<{ id: number; result?: ScriptResult; error?: string }>) => {
                if (event.data.id !== id) return;
                clearTimeout(timer);
                if (event.data.error !== undefined) reject(new Error(event.data.error));
                else resolve(event.data.result!);
            };
            const req: ScriptRequest = { id, source, bars, inputs, tolerant, ...(comparisons ? { comparisons } : {}) };
            w.postMessage(req);
        });
    return {
        run(source: string, bars: OHLCV[], inputs: Record<string, InputValue>, tolerant = false, comparisons?: ComparisonBars): Promise<ScriptResult> {
            const next = queue.then(() => once(source, bars, inputs, tolerant, comparisons));
            queue = next.catch(() => undefined);
            return next;
        },
        destroy(): void {
            worker?.terminate();
            worker = null;
        },
    };
}

let runStats: Map<string, { name: string; runs: number; ms: number }> | null = null;

/** Records each indicator's script runs until the returned function is called, which stops and returns them. Costs one null check per run when idle. */
export function startRunStats(): () => Map<string, { name: string; runs: number; ms: number }> {
    const mine = new Map<string, { name: string; runs: number; ms: number }>();
    runStats = mine;
    return () => {
        if (runStats === mine) runStats = null;
        return mine;
    };
}

/** The `js` engine: runs the indicator scripts the Script panel writes. */
export class ScriptEngine implements ScriptingEngine {
    readonly language = SCRIPT_LANGUAGE;
    readonly capabilities = { streaming: false, visibleRange: false, inputs: true, props: true };
    private readonly runner = createScriptRunner();
    private readonly specs = new Map<string, Promise<PaperSpec | undefined>>();

    constructor(private readonly specOf?: SpecLookup) {}

    private spec(symbol: string, bars: readonly OHLCV[]): Promise<PaperSpec> {
        let found = this.specs.get(symbol);
        if (!found) {
            found = (this.specOf?.(symbol) ?? Promise.resolve(undefined)).catch(() => undefined);
            this.specs.set(symbol, found);
            // A lookup that failed (terminal offline) is asked again on the next run.
            void found.then((s) => s ?? this.specs.delete(symbol));
        }
        return found.then((s) => s ?? fallbackSpec(symbol, bars));
    }

    async prepare(source: string, instanceId: string): Promise<PreparedScript> {
        const info = await this.runner.run(source, [], {}, true);
        const token: Token = { source, instanceId };
        return {
            language: this.language,
            inputs: info.inputs,
            // A strategy's account and costs, on the Properties tab of its settings.
            ...(info.strategy ? { props: strategyPropSchema(info.strategy.volume) } : {}),
            meta: { title: info.title, overlay: info.overlay, ...(info.precision !== undefined ? { precision: info.precision } : {}) },
            reactsToViewport: false,
            token,
        };
    }

    execute(req: ExecutionRequest, handlers: ExecutionHandlers): ExecutionSession {
        const { source, instanceId } = req.prepared.token as Token;
        const values: Record<string, InputValue> = { ...Object.fromEntries(req.prepared.inputs.map((i) => [i.key, i.defval])), ...req.inputs };
        const props: Record<string, InputValue> = { ...req.props };
        let snapshot: EngineContextSnapshot | null = null;
        let stopped = false;
        let running = false;
        let again = false;
        // shortcut: other symbols load again only when a bar opens or the inputs change, so their
        // forming bar lags within the chart's; fine while strategies act on closed bars.
        let compared: { key: string; bars: Promise<ComparisonBars> } | null = null;
        const comparisonsFor = (bars: OHLCV[]): Promise<ComparisonBars> | undefined => {
            const keys = comparisonKeys(req.prepared.inputs, values);
            const fetchSeries = req.fetchSeries;
            if (!keys.length || !fetchSeries || !bars.length) return undefined;
            const { symbol, timeframe } = req.market;
            const range = { from: bars[0]!.time, to: bars[bars.length - 1]!.time };
            const key = `${keys.join(',')}|${range.from}|${range.to}`;
            if (compared?.key === key) return compared.bars;
            const mine = { key, bars: loadComparisons(keys, symbol, (s) => fetchSeries(s, timeframe, range)) };
            compared = mine;
            // A failed load is tried again on the next run.
            mine.bars.catch(() => {
                if (compared === mine) compared = null;
            });
            return mine.bars;
        };

        const toModel = (bars: OHLCV[], out: ScriptResult, test: BacktestResult | null): IndicatorModel => {
            const series: LineLikeSeries[] = out.plots.map((p, ordinal) => ({
                id: stableSeriesId({ instanceId, kind: p.kind, title: p.title, ordinal }),
                title: p.title,
                paneId: '',
                kind: p.kind,
                points: bars.map((b, i) => ({ time: b.time, value: p.values[i] ?? null })),
                style: { color: p.color ?? CATEGORICAL[ordinal % CATEGORICAL.length] ?? ACCENT, width: p.width, lineStyle: p.lineStyle },
            }));
            snapshot = {
                language: SCRIPT_LANGUAGE,
                phase: 'idle',
                barIndex: bars.length - 1,
                meta: { title: out.title, overlay: out.overlay },
                plots: Object.fromEntries(series.map((s) => [s.title, s.points])),
                variables: { ...values },
                warnings: (test?.refused ?? []).map((r) => ({ message: r.reason, bar: Math.max(0, bars.findIndex((b) => b.time === r.time)) })),
                ...(test ? { strategy: test.state, trades: test.trades } : {}),
            };
            return {
                id: instanceId,
                title: out.title,
                overlay: out.overlay,
                paneHint: out.overlay ? 'price' : 'new',
                series,
                fills: [],
                backgrounds: [],
                priceLines: [],
                ...drawingsOf(instanceId, bars, out),
                inputs: out.inputs,
                inputValues: values,
                // The Properties tab is drawn from the model: without these it would drop away after the first run.
                ...(req.prepared.props ? { props: req.prepared.props, propValues: { ...Object.fromEntries(req.prepared.props.map((p) => [p.key, p.defval])), ...props } } : {}),
                ...(test ? { trades: test.executions } : {}),
            };
        };

        // Ticks that land during a run collapse into one re-run after it.
        const run = (): void => {
            if (stopped) return;
            if (running) {
                again = true;
                return;
            }
            running = true;
            const bars = req.getBars?.() ?? req.bars;
            const stats = runStats;
            const t0 = stats ? performance.now() : 0;
            Promise.resolve(comparisonsFor(bars))
                .then((comparisons) => this.runner.run(source, bars, values, false, comparisons))
                .then(async (out) => {
                    if (stats && runStats === stats) {
                        const row = stats.get(instanceId) ?? { name: out.title, runs: 0, ms: 0 };
                        row.runs += 1;
                        row.ms += performance.now() - t0;
                        stats.set(instanceId, row);
                    }
                    const test = out.target && out.strategy ? runBacktest(bars, out.target, { spec: await this.spec(req.market.symbol, bars), props: strategyProps(props, out.strategy.volume) }) : null;
                    if (stopped) return;
                    handlers.onModel(toModel(bars, out, test));
                    handlers.onDone?.();
                })
                .catch((err: unknown) => {
                    if (!stopped) handlers.onError?.(err instanceof Error ? err : new Error(String(err)));
                })
                .finally(() => {
                    running = false;
                    if (again) {
                        again = false;
                        run();
                    }
                });
        };

        if (req.historyState !== 'backfill') run();

        return {
            getContext: (select?: ContextSelect) => {
                if (!snapshot || !select) return Promise.resolve(snapshot);
                const picked = Object.fromEntries(select.map((k) => [k, snapshot![k]]));
                return Promise.resolve({ ...snapshot, ...picked });
            },
            stop: () => {
                stopped = true;
            },
            update: (next, nextProps) => {
                Object.assign(values, next);
                if (nextProps) Object.assign(props, nextProps);
                run();
            },
            setVisibleRange: () => {},
            notifyBars: (reason) => {
                if (reason !== 'backfill') run();
            },
        };
    }
}
