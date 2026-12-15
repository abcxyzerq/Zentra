/**
 * Worker-side execution and main-thread adaptive Worker Pool for the Backtest panel. Runs
 * scripts, backtest simulations, and unbounded parameter sweeps off the UI thread, decodes
 * combinations lazily in O(1), retains only Top-K summaries per ranking metric so RAM stays
 * flat even across tens of thousands of runs, and terminates every worker immediately on Stop.
 */
import type { InputSchema, InputValue, OHLCV } from '../../src/plugin';
import { compileScript, prepareBars, runPreparedScript, runScript, type ComparisonBars, type PreparedBars } from '../indicators/script/runtime';
import { tauri } from '../lib/tauri';
import type { PaperSpec } from '../replay/paper';
import { runBacktest, runBacktestSweepRun } from './backtest';
import { SPLIT_STRIDE, SplitStat } from './oos';
import { backtestReport, type BacktestReport } from './backtest-report';
import { LIVE_CURVE_STEPS, type LiveRunCurveSample, type LiveRunOutcome, type LiveSweepBatch } from './live-simulation';
import { strategyProps, type StrategyProps } from './properties';
import {
    combinationAt,
    createTopKCollector,
    rankRuns,
    retainTopRuns,
    sweepCount,
    TOP_K_PER_METRIC,
    type RankBy,
    type RunFigures,
    type SweepAxis,
} from './sweep';

/** Per-run watchdog: a single run that stays silent longer than this is assumed to loop forever. */
const RUN_TIMEOUT_MS = 10_000;
/** Minimum interval between progress posts during a sweep, so fast runs do not flood the message queue. */
const PROGRESS_INTERVAL_MS = 60;
/** Upper cap on parallel pool workers. */
const MAX_POOL_WORKERS = 16;
/**
 * Share of the machine's threads a sweep may use. With {@link WORKER_DUTY} it keeps a long sweep
 * at about an eighth of the threads busy: measured on a 12-core laptop, that holds the CPU near
 * 83 °C once its short boost window ends, where two thirds of the threads held it at the 95 °C limit.
 */
const POOL_THREAD_SHARE = 1 / 4;
/** A sweep worker works this long, then rests so it uses at most its duty share of a thread. */
const DUTY_SLICE_MS = 45;
/** Share of one thread each sweep worker uses, to keep the machine cool on long sweeps. */
export const WORKER_DUTY = 0.5;

export interface SweepRunSummary {
    /** Global combination index within the sweep. */
    index: number;
    inputs: Record<string, InputValue>;
    figures: RunFigures;
}

export interface BacktestRunDetail {
    report: BacktestReport;
    costs: number;
    refused: Array<{ time: number; reason: string }>;
    exitReasons: Array<[string, string]>;
}

export interface SweepResult {
    inputsSchema: InputSchema[];
    props: StrategyProps;
    /** Total combinations evaluated (may exceed `runs.length` when Top-K pruning applies). */
    totalTested: number;
    runs: SweepRunSummary[];
    /** Full thinned report for the top-ranked run under the requested `rankBy`. */
    detail: (BacktestRunDetail & { index: number }) | null;
    /**
     * Every combination's split figures by its index, {@link SPLIT_STRIDE} numbers each (see
     * {@link SplitStat}; NaN: no run), when the sweep has an out-of-sample split and at most
     * {@link MAX_SPLIT_STATS} combinations. The overfit summary counts every combination from it.
     */
    splitStats?: Float64Array;
}

/** Above this many combinations a sweep keeps no per-combination split figures (32 bytes each). */
export const MAX_SPLIT_STATS = 250_000;

function writeSplitStat(out: Float64Array, at: number, split: NonNullable<RunFigures['split']>): void {
    const o = at * SPLIT_STRIDE;
    out[o + SplitStat.isNet] = split.is.net;
    out[o + SplitStat.isTrades] = split.is.trades;
    out[o + SplitStat.oosNet] = split.oos.net;
    out[o + SplitStat.oosPF] = split.oos.profitFactor ?? (split.oos.net > 0 ? Infinity : 0);
}

export interface SweepRequest {
    source: string;
    name: string;
    barsKey: string;
    bars: OHLCV[];
    /** Other symbols the script compares against; sent and cached with `bars`, so `barsKey` names them too. */
    comparisons?: ComparisonBars;
    /** Explicit combinations (convenient for small calls/tests) OR lazy `base` + `axes`. */
    combos?: Array<Record<string, InputValue>>;
    base?: Record<string, InputValue>;
    axes?: SweepAxis[];
    /** Top runs retained per ranking metric (default {@link TOP_K_PER_METRIC}). */
    topK?: number;
    spec: PaperSpec;
    propValues: Record<string, InputValue>;
    start: number;
    symbol: string;
    rankBy: RankBy;
    curvePoints: number;
    /** Out-of-sample split time; see {@link BacktestOptions.split}. */
    split?: number;
}

export interface DetailRequest {
    source: string;
    barsKey: string;
    bars: OHLCV[];
    comparisons?: ComparisonBars;
    inputs: Record<string, InputValue>;
    spec: PaperSpec;
    propValues: Record<string, InputValue>;
    start: number;
    symbol: string;
    curvePoints: number;
    split?: number;
}

export type BacktestWorkerRequest =
    | { id: number; type: 'schema'; source: string }
    | ({
          id: number;
          type: 'sweep';
          bars?: OHLCV[];
          /** Half-open shard range `[startIndex, endIndex)` evaluated by this worker. */
          startIndex?: number;
          endIndex?: number;
          /** False on parallel pool shards: the coordinator fetches the merged winner's detail once. */
          includeDetail?: boolean;
      } & Omit<SweepRequest, 'bars'>)
    | ({ id: number; type: 'detail'; bars?: OHLCV[] } & Omit<DetailRequest, 'bars'>);

export type BacktestWorkerReply =
    | { id: number; type: 'schema'; inputs: InputSchema[] }
    | { id: number; type: 'progress'; done: number; total: number; batch?: LiveSweepBatch }
    | { id: number; type: 'sweep'; result: SweepResult }
    | { id: number; type: 'detail'; detail: BacktestRunDetail }
    | { id: number; type: 'error'; error: string };

/** Thrown when a running backtest or sweep is stopped by the user or superseded by a newer run. */
export class BacktestCancelledError extends Error {
    constructor() {
        super('Backtest stopped.');
        this.name = 'BacktestCancelledError';
    }
}

/**
 * Pick how many parallel workers to run for a sweep: leaves cores for the UI/OS, avoids spawning
 * workers for tiny sweeps, and throttles concurrency on very large bar sets to protect RAM.
 */
export function chooseWorkerCount(totalCombos: number, barCount: number, hardwareConcurrency?: number): number {
    if (totalCombos < 8) return 1;
    const memCap = barCount > 150_000 ? 1 : barCount > 60_000 ? 2 : MAX_POOL_WORKERS;
    const cores = hardwareConcurrency ?? (typeof navigator !== 'undefined' ? navigator.hardwareConcurrency : 4);
    const coreCap = Math.max(1, Math.min(MAX_POOL_WORKERS, Math.floor((cores || 4) * POOL_THREAD_SHARE)));
    const shardCap = Math.max(1, Math.floor(totalCombos / 4));
    return Math.max(1, Math.min(memCap, coreCap, shardCap));
}

function buildDetail(
    bars: readonly OHLCV[],
    target: NonNullable<ReturnType<typeof runPreparedScript>['target']>,
    spec: PaperSpec,
    props: StrategyProps,
    start: number,
    symbol: string,
    curvePoints: number,
    split: number | undefined,
): { detail: BacktestRunDetail; figures: RunFigures } {
    const bt = runBacktest(bars, target, { spec, props, start, ...(split === undefined ? {} : { split }) });
    const report = backtestReport(bt, props.capital, symbol, curvePoints);
    const exitReasons: Array<[string, string]> = [];
    for (const t of bt.trades) {
        if (!t.open && t.exit?.comment) exitReasons.push([`backtest#${t.id}`, t.exit.comment]);
    }
    const figures: RunFigures = {
        net: report.stats.net,
        profitFactor: report.stats.profitFactor,
        winRate: report.stats.winRate,
        maxDrawdown: report.maxDrawdown,
        trades: report.stats.trades,
        ...(bt.split ? { split: bt.split } : {}),
    };
    return { detail: { report, costs: bt.costs, refused: bt.refused, exitReasons }, figures };
}

function statsOfOne(split: NonNullable<RunFigures['split']>): Float64Array {
    const out = new Float64Array(SPLIT_STRIDE);
    writeSplitStat(out, 0, split);
    return out;
}

/**
 * Pure message handler run inside each backtest Web Worker (and directly in unit tests).
 * Caches the latest dataset's pre-extracted OHLCV arrays and compiled script, decodes sweep
 * combinations lazily in O(1), and keeps only the Top-K runs across all ranking metrics.
 */
/**
 * `duty` below 1 makes a sweep rest between runs so the worker uses at most that share of a thread;
 * at 1 (the default) the handler never yields and replies before it returns.
 */
export function createBacktestWorkerHandler(post: (msg: BacktestWorkerReply) => void, duty = 1): (req: BacktestWorkerRequest) => Promise<void> {
    let cachedBars: { key: string; raw: OHLCV[]; prepared: PreparedBars } | null = null;
    let cachedScript: { source: string; fn: (...args: unknown[]) => unknown } | null = null;

    const getBars = (key: string, incoming?: OHLCV[], comparisons?: ComparisonBars) => {
        if (incoming) {
            cachedBars = { key, raw: incoming, prepared: prepareBars(incoming, comparisons) };
            return cachedBars;
        }
        if (cachedBars && cachedBars.key === key) return cachedBars;
        throw new Error('Backtest bars are no longer cached in the worker.');
    };

    const getScript = (source: string) => {
        if (cachedScript && cachedScript.source === source) return cachedScript.fn;
        const fn = compileScript(source);
        cachedScript = { source, fn };
        return fn;
    };

    return async (req: BacktestWorkerRequest): Promise<void> => {
        try {
            if (req.type === 'schema') {
                const out = runScript(req.source, [], {}, true);
                post({ id: req.id, type: 'schema', inputs: out.inputs });
                return;
            }
            if (req.type === 'detail') {
                const data = getBars(req.barsKey, req.bars, req.comparisons);
                const fn = getScript(req.source);
                const out = runPreparedScript(fn, data.prepared, req.inputs, { headless: true });
                if (!out.target || !out.strategy) throw new Error('This script is not a strategy: it never calls target().');
                const props = strategyProps(req.propValues, out.strategy.volume);
                const { detail } = buildDetail(data.raw, out.target, req.spec, props, req.start, req.symbol, req.curvePoints, req.split);
                post({ id: req.id, type: 'detail', detail });
                return;
            }

            // ---- sweep (1 or many combinations, explicit or lazy sharded) ----
            const data = getBars(req.barsKey, req.bars, req.comparisons);
            const fn = getScript(req.source);
            const axes = req.axes ?? [];
            const base = req.base ?? {};
            const totalAll = req.combos ? req.combos.length : sweepCount(axes);
            const startIdx = Math.max(0, req.startIndex ?? 0);
            const endIdx = Math.min(totalAll, req.endIndex ?? totalAll);
            const sliceLen = Math.max(0, endIdx - startIdx);
            const includeDetail = req.includeDetail !== false;
            const comboAt = (idx: number): Record<string, InputValue> => (req.combos ? req.combos[idx]! : combinationAt(base, axes, idx));
            const runOpts = (props: StrategyProps) => ({ spec: req.spec, props, start: req.start, ...(req.split === undefined ? {} : { split: req.split }) });

            if (sliceLen === 0) {
                post({ id: req.id, type: 'sweep', result: { inputsSchema: [], props: strategyProps(req.propValues, 0.1), totalTested: 0, runs: [], detail: null, ...(req.split === undefined ? {} : { splitStats: new Float64Array(0) }) } });
                return;
            }

            if (totalAll === 1 && sliceLen === 1) {
                const combo = comboAt(0);
                const out = runPreparedScript(fn, data.prepared, combo, { headless: true });
                if (!out.target || !out.strategy) throw new Error(`${req.name || 'This script'} is not a strategy: it never calls target().`);
                const props = strategyProps(req.propValues, out.strategy.volume);
                const { detail, figures } = buildDetail(data.raw, out.target, req.spec, props, req.start, req.symbol, req.curvePoints, req.split);
                const run = runBacktestSweepRun(data.raw, out.target, runOpts(props), LIVE_CURVE_STEPS);
                const outcome = { net: figures.net, maxDrawdown: figures.maxDrawdown, trades: figures.trades, winRate: figures.winRate };
                const sample = { net: figures.net, maxDrawdown: figures.maxDrawdown, winRate: (figures.winRate ?? 0) * 100, points: run.curve, maxLossStreak: run.maxLossStreak };
                post({ id: req.id, type: 'progress', done: 1, total: 1, batch: { outcomes: [outcome], curves: [sample] } });
                post({
                    id: req.id,
                    type: 'sweep',
                    result: {
                        inputsSchema: out.inputs,
                        props,
                        totalTested: 1,
                        runs: [{ index: 0, inputs: combo, figures }],
                        detail: includeDetail ? { index: 0, ...detail } : null,
                        ...(figures.split ? { splitStats: statsOfOne(figures.split) } : {}),
                    },
                });
                return;
            }

            let inputsSchema: InputSchema[] = [];
            let props: StrategyProps | null = null;
            const topK = req.topK ?? TOP_K_PER_METRIC;
            const collector = createTopKCollector<SweepRunSummary>((r) => r.figures, topK);
            let totalTested = 0;
            let lastProgressAt = 0;
            let pendingOutcomes: LiveRunOutcome[] = [];
            let pendingCurves: LiveRunCurveSample[] = [];
            const splitStats = req.split !== undefined && totalAll <= MAX_SPLIT_STATS ? new Float64Array(sliceLen * SPLIT_STRIDE).fill(NaN) : undefined;

            let sliceStart = performance.now();
            for (let idx = startIdx; idx < endIdx; idx += 1) {
                if (duty < 1) {
                    const worked = performance.now() - sliceStart;
                    if (worked >= DUTY_SLICE_MS) {
                        await new Promise((r) => setTimeout(r, (worked * (1 - duty)) / duty));
                        sliceStart = performance.now();
                    }
                }
                const combo = comboAt(idx);
                const out = runPreparedScript(fn, data.prepared, combo, { headless: true });
                if (idx === startIdx) {
                    if (!out.strategy) throw new Error(`${req.name || 'This script'} is not a strategy: it never calls target().`);
                    inputsSchema = out.inputs;
                    props = strategyProps(req.propValues, out.strategy.volume);
                }
                if (out.target && props) {
                    const { figures, curve, maxLossStreak } = runBacktestSweepRun(data.raw, out.target, runOpts(props), LIVE_CURVE_STEPS);
                    collector.add({ index: idx, inputs: combo, figures });
                    if (splitStats && figures.split) writeSplitStat(splitStats, idx - startIdx, figures.split);
                    totalTested += 1;
                    pendingOutcomes.push({
                        net: figures.net,
                        maxDrawdown: figures.maxDrawdown,
                        trades: figures.trades,
                        winRate: figures.winRate,
                    });
                    pendingCurves.push({ net: figures.net, maxDrawdown: figures.maxDrawdown, winRate: (figures.winRate ?? 0) * 100, points: curve, maxLossStreak });
                }
                const done = idx - startIdx + 1;
                const now = performance.now();
                if (done === 1 || done === sliceLen || now - lastProgressAt >= PROGRESS_INTERVAL_MS) {
                    lastProgressAt = now;
                    const batch: LiveSweepBatch | undefined =
                        pendingOutcomes.length || pendingCurves.length
                            ? { outcomes: pendingOutcomes, ...(pendingCurves.length ? { curves: pendingCurves } : {}) }
                            : undefined;
                    pendingOutcomes = [];
                    pendingCurves = [];
                    post({ id: req.id, type: 'progress', done, total: sliceLen, ...(batch ? { batch } : {}) });
                }
            }

            const runs = collector.results();
            if (!props || !runs.length) throw new Error(`${req.name || 'This script'} is not a strategy: it never calls target().`);

            let detail: (BacktestRunDetail & { index: number }) | null = null;
            if (includeDetail) {
                const best = rankRuns(runs, (r) => r.figures, req.rankBy)[0]!;
                const bestOut = runPreparedScript(fn, data.prepared, best.inputs, { headless: true });
                if (bestOut.target) {
                    detail = { index: best.index, ...buildDetail(data.raw, bestOut.target, req.spec, props, req.start, req.symbol, req.curvePoints, req.split).detail };
                }
            }
            post({ id: req.id, type: 'sweep', result: { inputsSchema, props, totalTested, runs, detail, ...(splitStats ? { splitStats } : {}) } });
        } catch (err) {
            post({ id: req.id, type: 'error', error: err instanceof Error ? err.message : String(err) });
        }
    };
}

export interface BacktestRunner {
    schema(source: string): Promise<InputSchema[]>;
    sweep(req: SweepRequest, onProgress?: (done: number, total: number, workers: number, batch?: LiveSweepBatch) => void): Promise<SweepResult>;
    detail(req: DetailRequest): Promise<BacktestRunDetail>;
    /** Immediately terminate every running worker and drop worker memory. */
    cancel(): void;
    /** Terminate all workers when the panel unmounts. */
    destroy(): void;
}

interface WorkerSlot {
    worker: Worker;
    barsKey: string;
}

/** Extra sweep workers stay warm this long after a sweep, so the markets of one test reuse them. */
const POOL_IDLE_MS = 60_000;
/** How long after a sweep the app stays in efficiency mode, waiting for the next market's sweep. */
const POWER_RELEASE_MS = 1000;

/**
 * Main-thread handle to the adaptive backtest Worker Pool. Keeps one warm primary worker for fast
 * detail lookups, grows extra workers on demand for large sweeps and keeps them for the next market
 * until the pool sits idle, and terminates every worker immediately on cancel or timeout.
 */
export function createBacktestRunner(): BacktestRunner {
    let primary: WorkerSlot | null = null;
    let extras: WorkerSlot[] = [];
    let idleTimer: ReturnType<typeof setTimeout> | undefined;
    let powerTimer: ReturnType<typeof setTimeout> | undefined;
    let nextId = 0;
    let activeCancel: (() => void) | null = null;

    // Efficiency mode caps the app's clocks while sweeps run: at full clocks a long sweep holds a
    // laptop CPU at its thermal limit. It ends a moment after the last sweep, so back-to-back
    // markets do not toggle it.
    const powerSaving = (on: boolean): void => void tauri()?.core.invoke('power_saving', { on }).catch(() => {});
    const holdPowerSaving = (): void => {
        clearTimeout(powerTimer);
        powerSaving(true);
    };
    const releasePowerSaving = (): void => {
        clearTimeout(powerTimer);
        powerTimer = setTimeout(() => powerSaving(false), POWER_RELEASE_MS);
    };

    const spawn = (): Worker => new Worker(new URL('./backtest-worker.ts', import.meta.url), { type: 'module' });

    const killSlot = (slot: WorkerSlot | null) => {
        if (!slot) return;
        extras = extras.filter((s) => s !== slot);
        slot.worker.onmessage = null;
        slot.worker.onerror = null;
        slot.worker.terminate();
    };

    const killPrimary = () => {
        killSlot(primary);
        primary = null;
    };

    const killExtras = () => {
        clearTimeout(idleTimer);
        for (const s of [...extras]) killSlot(s);
    };

    const ensurePrimary = (): WorkerSlot => {
        if (!primary) primary = { worker: spawn(), barsKey: '' };
        return primary;
    };

    const cancel = (): void => {
        const fn = activeCancel;
        activeCancel = null;
        fn?.();
    };

    /** Run one request on a given WorkerSlot with its own per-run watchdog timer. */
    const callSlot = <T>(
        slot: WorkerSlot,
        build: (id: number) => BacktestWorkerRequest,
        handle: (msg: BacktestWorkerReply, done: (value: T) => void, resetTimer: () => void) => void,
        onAbortRegister?: (abort: () => void) => void,
    ): Promise<T> =>
        new Promise<T>((resolve, reject) => {
            const id = (nextId += 1);
            let settled = false;
            let timer: ReturnType<typeof setTimeout>;
            const cleanup = () => {
                clearTimeout(timer);
                slot.worker.onmessage = null;
                slot.worker.onerror = null;
            };
            const finish = (value: T) => {
                if (settled) return;
                settled = true;
                cleanup();
                resolve(value);
            };
            const fail = (err: Error) => {
                if (settled) return;
                settled = true;
                cleanup();
                reject(err);
            };
            const arm = (): ReturnType<typeof setTimeout> =>
                setTimeout(() => {
                    if (settled) return;
                    if (primary === slot) killPrimary();
                    else killSlot(slot);
                    fail(new Error(`The script ran longer than ${RUN_TIMEOUT_MS / 1000} s and was stopped. Look for an endless loop.`));
                }, RUN_TIMEOUT_MS);
            const resetTimer = () => {
                if (settled) return;
                clearTimeout(timer);
                timer = arm();
            };
            timer = arm();
            slot.worker.onmessage = (event: MessageEvent<BacktestWorkerReply>) => {
                const msg = event.data;
                if (msg.id !== id) return;
                if (msg.type === 'error') {
                    fail(new Error(msg.error));
                    return;
                }
                handle(msg, finish, resetTimer);
            };
            slot.worker.onerror = (event: ErrorEvent) => {
                if (primary === slot) killPrimary();
                else killSlot(slot);
                fail(new Error(event.message || 'Backtest worker crashed.'));
            };
            onAbortRegister?.(() => {
                if (settled) return;
                if (primary === slot) killPrimary();
                else killSlot(slot);
                fail(new BacktestCancelledError());
            });
            slot.worker.postMessage(build(id));
        });

    const runSingle = <T>(
        build: (id: number, slot: WorkerSlot) => BacktestWorkerRequest,
        handle: (msg: BacktestWorkerReply, done: (value: T) => void, resetTimer: () => void, slot: WorkerSlot) => void,
    ): Promise<T> => {
        cancel();
        const slot = ensurePrimary();
        let abortFn: (() => void) | null = null;
        const cancelMe = () => abortFn?.();
        activeCancel = cancelMe;
        return callSlot<T>(
            slot,
            (id) => build(id, slot),
            (msg, done, resetTimer) => handle(msg, done, resetTimer, slot),
            (abort) => {
                abortFn = abort;
            },
        ).finally(() => {
            if (activeCancel === cancelMe) activeCancel = null;
        });
    };

    const detail = (req: DetailRequest): Promise<BacktestRunDetail> =>
        runSingle<BacktestRunDetail>(
            (id, slot) => {
                const sendBars = slot.barsKey !== req.barsKey;
                const { bars, comparisons, ...rest } = req;
                return { id, type: 'detail', ...rest, ...(sendBars ? { bars, comparisons } : {}) };
            },
            (msg, done, _reset, slot) => {
                if (msg.type === 'detail') {
                    slot.barsKey = req.barsKey;
                    done(msg.detail);
                }
            },
        );

    return {
        schema(source) {
            return runSingle<InputSchema[]>(
                (id) => ({ id, type: 'schema', source }),
                (msg, done) => {
                    if (msg.type === 'schema') done(msg.inputs);
                },
            );
        },

        async sweep(req, onProgress) {
            cancel();
            const totalCombos = req.combos ? req.combos.length : sweepCount(req.axes ?? []);
            const workers = chooseWorkerCount(totalCombos, req.bars.length);
            const topK = req.topK ?? TOP_K_PER_METRIC;
            holdPowerSaving();

            if (workers <= 1) {
                return runSingle<SweepResult>(
                    (id, slot) => {
                        const sendBars = slot.barsKey !== req.barsKey;
                        const { bars, comparisons, ...rest } = req;
                        return { id, type: 'sweep', ...rest, topK, includeDetail: true, ...(sendBars ? { bars, comparisons } : {}) };
                    },
                    (msg, done, resetTimer, slot) => {
                        if (msg.type === 'progress') {
                            slot.barsKey = req.barsKey;
                            resetTimer();
                            onProgress?.(msg.done, totalCombos, 1, msg.batch);
                        } else if (msg.type === 'sweep') {
                            slot.barsKey = req.barsKey;
                            done(msg.result);
                        }
                    },
                ).finally(releasePowerSaving);
            }

            // Parallel pool: primary handles shard 0; the kept extra workers handle shards 1..W-1.
            const primarySlot = ensurePrimary();
            clearTimeout(idleTimer);
            while (extras.length < workers - 1) extras.push({ worker: spawn(), barsKey: '' });
            const extraSlots = extras.slice(0, workers - 1);
            const slots: WorkerSlot[] = [primarySlot, ...extraSlots];
            const shardDone = new Array<number>(workers).fill(0);
            const aborts: Array<() => void> = [];
            let cancelled = false;

            const cancelAll = () => {
                cancelled = true;
                for (const a of aborts) a();
                killExtras();
                killPrimary();
            };
            activeCancel = cancelAll;

            try {
                const { bars, comparisons, ...rest } = req;
                const shardPromises = slots.map((slot, w) => {
                    const startIndex = Math.floor((w * totalCombos) / workers);
                    const endIndex = Math.floor(((w + 1) * totalCombos) / workers);
                    const sendBars = slot.barsKey !== req.barsKey;
                    return callSlot<SweepResult>(
                        slot,
                        (id) => ({
                            id,
                            type: 'sweep',
                            ...rest,
                            topK,
                            startIndex,
                            endIndex,
                            includeDetail: false,
                            ...(sendBars ? { bars, comparisons } : {}),
                        }),
                        (msg, done, resetTimer) => {
                            if (msg.type === 'progress') {
                                slot.barsKey = req.barsKey;
                                resetTimer();
                                shardDone[w] = msg.done;
                                const sum = shardDone.reduce((a, b) => a + b, 0);
                                onProgress?.(sum, totalCombos, workers, msg.batch);
                            } else if (msg.type === 'sweep') {
                                slot.barsKey = req.barsKey;
                                shardDone[w] = endIndex - startIndex;
                                done(msg.result);
                            }
                        },
                        (abort) => aborts.push(abort),
                    );
                });

                const parts = await Promise.all(shardPromises);
                if (cancelled) throw new BacktestCancelledError();

                const first = parts.find((p) => p.runs.length > 0);
                if (!first) throw new Error(`${req.name || 'This script'} is not a strategy: it never calls target().`);
                const totalTested = parts.reduce((sum, p) => sum + p.totalTested, 0);
                const merged = retainTopRuns(
                    parts.flatMap((p) => p.runs),
                    (r) => r.figures,
                    topK,
                );
                const winner = rankRuns(merged, (r) => r.figures, req.rankBy)[0]!;

                // Fetch full thinned detail for the overall winner on the already-warm primary worker (zero bar cloning).
                const winnerDetail = await callSlot<BacktestRunDetail>(
                    primarySlot,
                    (id) => ({
                        id,
                        type: 'detail',
                        source: req.source,
                        barsKey: req.barsKey,
                        inputs: winner.inputs,
                        spec: req.spec,
                        propValues: req.propValues,
                        start: req.start,
                        symbol: req.symbol,
                        curvePoints: req.curvePoints,
                        ...(req.split === undefined ? {} : { split: req.split }),
                        ...(primarySlot.barsKey !== req.barsKey ? { bars, comparisons } : {}),
                    }),
                    (msg, done) => {
                        if (msg.type === 'detail') {
                            primarySlot.barsKey = req.barsKey;
                            done(msg.detail);
                        }
                    },
                    (abort) => aborts.push(abort),
                );
                if (cancelled) throw new BacktestCancelledError();

                let splitStats: Float64Array | undefined;
                if (parts.every((p) => p.splitStats)) {
                    splitStats = new Float64Array(totalCombos * SPLIT_STRIDE);
                    parts.forEach((p, w) => splitStats!.set(p.splitStats!, Math.floor((w * totalCombos) / workers) * SPLIT_STRIDE));
                }
                return {
                    inputsSchema: first.inputsSchema,
                    props: first.props,
                    totalTested,
                    runs: merged,
                    detail: { index: winner.index, ...winnerDetail },
                    ...(splitStats ? { splitStats } : {}),
                };
            } catch (err) {
                for (const a of aborts) a();
                throw err;
            } finally {
                if (activeCancel === cancelAll) activeCancel = null;
                clearTimeout(idleTimer);
                idleTimer = setTimeout(killExtras, POOL_IDLE_MS);
                releasePowerSaving();
            }
        },

        detail,
        cancel,
        destroy() {
            cancel();
            clearTimeout(powerTimer);
            powerSaving(false);
            killExtras();
            killPrimary();
        },
    };
}
