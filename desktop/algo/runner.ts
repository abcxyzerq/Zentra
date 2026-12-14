/**
 * Runs strategies live against the ZentraAlgo Expert Advisor. On every closed bar of a
 * strategy's market it reruns the script over the closed bars and sends the EA the position the
 * strategy wants; the EA trades the difference. The same wish is sent again after a reconnect,
 * which the EA treats as a no-op when nothing changed, so a restart never doubles a position.
 */
import type { InputValue, OHLCV } from '../../src/plugin';
import { Mt5Error, type Mt5Provider } from '../../src/data/providers/mt5';
import { createEmitter } from '../lib/emitter';
import { readJson, writeJson } from '../lib/storage';
import { createScriptRunner } from '../indicators/script/engine';
import { wantAt, type Want } from './reconcile';

export const ALGO_BRIDGE_URL = 'ws://127.0.0.1:18768';
/** The magic numbers the EA accepts by default; each strategy takes one. */
export const MAGIC_FROM = 770_000;
const STORE_KEY = 'zentra.algo.live';
/** Closed bars a live run sees: enough for long averages, small enough to run every bar. */
const LIVE_BARS = 2000;
/** Broker refusals in a row before a strategy is stopped. */
export const MAX_TRADE_FAILURES = 3;

/** The connection is down or busy: the wish is sent again once it is back. */
const TRANSIENT = new Set(['timeout', 'bridge-offline', 'terminal-offline', 'disposed', 'history-loading']);
/** Refusals that only the user can fix: the EA's inputs, the symbol, or an outdated EA. */
const FATAL = new Set(['bad-magic', 'too-large', 'trading-off', 'symbol-busy', 'unknown-symbol', 'bad-side', 'bad-volume', 'unknown-op', 'unsupported-timeframe']);

/**
 * What a failed live run leads to. `failures` counts the broker refusals in a row, this one
 * included. Anything that is not an `Mt5Error` came from the script itself.
 */
export function liveErrorAction(error: Error, failures: number): 'stop' | 'wait' | 'retry' {
    if (!(error instanceof Mt5Error)) return 'stop';
    if (TRANSIENT.has(error.code)) return 'wait';
    if (FATAL.has(error.code)) return 'stop';
    return failures >= MAX_TRADE_FAILURES ? 'stop' : 'retry';
}

export interface LiveStrategy {
    id: string;
    name: string;
    source: string;
    /** The symbol as the terminal names it, such as EURUSDc. */
    symbol: string;
    timeframe: string;
    magic: number;
    inputs: Record<string, InputValue>;
}

export interface LiveState {
    strategy: LiveStrategy;
    /** The last wish sent, and when; null before the first. `spent`: its position has closed, so the EA waits for a new signal. */
    sent: { want: Want; at: number; spent: boolean } | null;
    error: string | null;
}

export interface AlgoRunner {
    readonly connected: boolean;
    list(): LiveState[];
    start(strategy: LiveStrategy): void;
    /** New inputs or code for a running strategy: it reruns at once on the bars already closed. */
    update(id: string, patch: Partial<Pick<LiveStrategy, 'inputs' | 'source' | 'name'>>): void;
    stop(id: string): void;
    /** A magic number no running strategy uses. */
    freeMagic(): number;
    on(listener: () => void): () => void;
}

type Call = Pick<Mt5Provider, 'call' | 'getBars' | 'subscribe' | 'onStatusChange'>;

/**
 * `onStopped` hears of a strategy the runner stopped on its own after an error; its position
 * stays open.
 */
export function createAlgoRunner(provider: Call, onStopped: (state: LiveState, reason: string) => void = () => {}): AlgoRunner {
    const scripts = createScriptRunner();
    const changes = createEmitter<[]>();
    const live = new Map<string, { state: LiveState; off: () => void; lastBar: number; busy: boolean; again: boolean; failures: number }>();
    let connected = false;
    const save = () => writeJson(STORE_KEY, [...live.values()].map((l) => l.state.strategy));

    /** Rerun the strategy over the closed bars and send the EA its wish at the last of them. */
    const evaluate = async (id: string, formingBar: number): Promise<void> => {
        const entry = live.get(id);
        if (!entry) return;
        // An update during a run must not be lost: run once more when this one ends.
        if (entry.busy) {
            entry.again = true;
            return;
        }
        entry.busy = true;
        entry.again = false;
        const { strategy } = entry.state;
        try {
            const bars: OHLCV[] = (await provider.getBars(strategy.symbol, strategy.timeframe, { limit: LIVE_BARS + 1 })).filter((b) => b.time < formingBar);
            const out = await scripts.run(strategy.source, bars, strategy.inputs);
            if (!out.target) throw new Error('The script has no target(): it is not a strategy.');
            let want: Want | null = null;
            for (let i = 0; i < bars.length; i += 1) want = wantAt(out.target, i, want);
            if (!want) return;
            // The signal's bar time tells the EA which signal this is, so it never reopens a position that signal already had.
            const signalTime = want.since >= 0 ? (bars[want.since]?.time ?? 0) : 0;
            const reply = await provider.call<{ spent?: boolean } | undefined>('target', {
                magic: strategy.magic,
                symbol: strategy.symbol,
                side: want.side,
                volume: want.volume,
                sl: want.sl,
                tp: want.tp,
                entry: signalTime,
                comment: strategy.name.slice(0, 24),
            });
            if (live.get(id) !== entry) return;
            entry.state.sent = { want, at: Date.now(), spent: reply?.spent === true };
            entry.state.error = null;
            entry.failures = 0;
        } catch (err) {
            if (live.get(id) === entry) onLiveError(entry, err instanceof Error ? err : new Error(String(err)));
        } finally {
            entry.busy = false;
            changes.emit();
            if (entry.again && live.get(id) === entry) void evaluate(id, entry.lastBar);
        }
    };

    /** A live run failed: the script threw, the terminal refused the trade, or the EA is gone. */
    const onLiveError = (entry: { state: LiveState; failures: number }, error: Error): void => {
        const broker = error instanceof Mt5Error && !TRANSIENT.has(error.code);
        if (broker) entry.failures += 1;
        entry.state.error = error.message;
        if (liveErrorAction(error, entry.failures) !== 'stop') return;
        runner.stop(entry.state.strategy.id);
        onStopped(entry.state, error.message);
    };

    const runner: AlgoRunner = {
        get connected() {
            return connected;
        },
        list: () => [...live.values()].map((l) => l.state),
        start(strategy) {
            runner.stop(strategy.id);
            const entry = { state: { strategy, sent: null, error: null } as LiveState, off: () => {}, lastBar: 0, busy: false, again: false, failures: 0 };
            live.set(strategy.id, entry);
            entry.off = provider.subscribe(strategy.symbol, strategy.timeframe, (bar) => {
                // A bar with a newer open time means the previous one closed.
                if (bar.time <= entry.lastBar) return;
                const first = entry.lastBar === 0;
                entry.lastBar = bar.time;
                if (!first || connected) void evaluate(strategy.id, bar.time);
            });
            save();
            changes.emit();
        },
        update(id, patch) {
            const entry = live.get(id);
            if (!entry) return;
            entry.state.strategy = { ...entry.state.strategy, ...patch };
            entry.failures = 0;
            save();
            changes.emit();
            if (entry.lastBar) void evaluate(id, entry.lastBar);
        },
        stop(id) {
            const entry = live.get(id);
            if (!entry) return;
            entry.off();
            live.delete(id);
            save();
            changes.emit();
        },
        freeMagic() {
            const used = new Set([...live.values()].map((l) => l.state.strategy.magic));
            let magic = MAGIC_FROM;
            while (used.has(magic)) magic += 1;
            return magic;
        },
        on: changes.on,
    };

    provider.onStatusChange((status) => {
        const was = connected;
        connected = status.terminal;
        // Back online: send every wish again; the EA ignores the ones already in place.
        if (connected && !was) for (const [id, entry] of live) if (entry.lastBar) void evaluate(id, entry.lastBar);
        changes.emit();
    });

    const saved = readJson(STORE_KEY);
    if (Array.isArray(saved)) {
        for (const s of saved as LiveStrategy[]) if (s && typeof s.id === 'string' && typeof s.source === 'string' && typeof s.magic === 'number') runner.start(s);
    }
    return runner;
}
