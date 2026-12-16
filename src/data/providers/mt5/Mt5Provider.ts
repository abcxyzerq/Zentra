import type { OHLCV } from '../../../core/model/ohlcv';
import type { BarRange, SymbolInfo } from '../../../core/ports/MarketDataFeed';
import type { DataProvider, ProviderInfo, SymbolDescriptor } from '../../../core/ports/DataProvider';
import type { Unsubscribe } from '../../../core/util/types';
import { mt5SymbolIcon } from './symbol-icons';

/** Where Zentra's bridge accepts chart connections. */
export const DEFAULT_MT5_BRIDGE_URL = 'ws://127.0.0.1:18766';

/** Timeframes the bridge serves natively (canonical keys). The seconds are built from ticks by ZentraBridge 1.14 and later. */
const NATIVE = new Set(['15S', '30S', '1', '2', '3', '4', '5', '6', '10', '12', '15', '20', '30', '60', '120', '180', '240', '360', '480', '720', 'D', 'W', 'M']);
const NATIVE_MINUTES = [1, 2, 3, 4, 5, 6, 10, 12, 15, 20, 30, 60, 120, 180, 240, 360, 480, 720];
const SUPPORTED_TIMEFRAMES = ['15S', '30S', '1', '2', '3', '4', '5', '6', '10', '12', '15', '20', '30', '45', '60', '120', '180', '240', '360', '480', '720', 'D', 'W', 'M'];

const TF_NORMALIZE: Record<string, string> = {
    '15s': '15S', '30s': '30S',
    '1m': '1', '2m': '2', '3m': '3', '4m': '4', '5m': '5', '6m': '6', '10m': '10', '12m': '12', '15m': '15', '20m': '20', '30m': '30', '45m': '45',
    '1h': '60', '2h': '120', '3h': '180', '4h': '240', '6h': '360', '8h': '480', '12h': '720',
    '1d': 'D', '1w': 'W', '1mo': 'M', '1D': 'D', '1W': 'W', '1M': 'M', '4H': '240',
};

/** History is still downloading in the terminal: retry this many times, this far apart. */
const HISTORY_RETRIES = 20;
/** A seconds timeframe waits for a month of ticks, which can take minutes on a slow line. */
const TICK_HISTORY_RETRIES = 360;
const HISTORY_RETRY_MS = 500;
const RECONNECT_MIN_MS = 1_000;
const RECONNECT_MAX_MS = 10_000;
/** Live updates for timeframes the terminal lacks are polled at this interval. */
const AGGREGATE_POLL_MS = 1_000;

/** `[openTimeMs, open, high, low, close, volume]`, as the bridge sends bars. */
export type Mt5BarRow = [number, number, number, number, number, number];

/** Bridge connection state, for hosts that show it. */
export interface Mt5Status {
    /** The bridge in Zentra is reachable. */
    bridge: boolean;
    /** A terminal running the ZentraBridge Expert Advisor is connected to the bridge. */
    terminal: boolean;
    /** The trade server the terminal is logged in to. */
    server?: string;
    /** The broker company name. */
    company?: string;
    /** The account number the terminal is logged in to. */
    login?: number;
}

type WebSocketLike = Pick<WebSocket, 'readyState' | 'send' | 'close'> & {
    onopen: ((ev: Event) => unknown) | null;
    onclose: ((ev: CloseEvent) => unknown) | null;
    onerror: ((ev: Event) => unknown) | null;
    onmessage: ((ev: MessageEvent) => unknown) | null;
};

export interface Mt5ProviderOptions {
    /** Bridge WebSocket URL. Default {@link DEFAULT_MT5_BRIDGE_URL}. */
    url?: string;
    /** How long a request waits for the terminal to answer. Default 120 s: the terminal builds a
     *  timeframe's history on first use, which takes tens of seconds for long timeframes. */
    requestTimeoutMs?: number;
    /** How long a request waits for a terminal to connect before failing. Default 30 s. */
    terminalWaitMs?: number;
    /** WebSocket constructor; defaults to the global one. */
    WebSocket?: new (url: string) => WebSocketLike;
    /** The Expert Advisor the bridge expects, named when no terminal is connected. Default `ZentraBridge`. */
    expertAdvisor?: string;
}

/** A bridge or terminal error. `code` is stable: `terminal-offline`, `unknown-symbol`, … */
export class Mt5Error extends Error {
    constructor(readonly code: string, message: string) {
        super(message);
        this.name = 'Mt5Error';
    }
}

interface RawSymbol { ticker: string; description?: string; type?: string; path?: string }
interface RawInfo { ticker: string; description?: string; type?: string; digits: number; tickSize?: number; spread?: number; currencyBase?: string; currencyProfit?: string }
interface Pending { resolve: (data: unknown) => void; reject: (err: Error) => void; timer: ReturnType<typeof setTimeout> }
interface Stream { symbol: string; tf: string; listeners: Set<(bar: OHLCV) => void> }

/** Normalize a user timeframe to a canonical key. */
export function normalizeTf(tf: string): string {
    const t = tf.trim();
    return TF_NORMALIZE[t] ?? TF_NORMALIZE[t.toLowerCase()] ?? t;
}

export function rowToBar(row: Mt5BarRow): OHLCV {
    return { time: row[0], open: row[1], high: row[2], low: row[3], close: row[4], volume: row[5] };
}

/** Sort by open-time and drop duplicate open-times (incoming wins) — the bar contract. */
export function dedupeSorted(bars: OHLCV[]): OHLCV[] {
    const byTime = new Map<number, OHLCV>();
    for (const b of bars) byTime.set(b.time, b);
    return [...byTime.values()].sort((a, b) => a.time - b.time);
}

/** Aggregate ascending sub-bars into `bucketMs` buckets aligned to the epoch. */
export function aggregate(sub: OHLCV[], bucketMs: number): OHLCV[] {
    const out: OHLCV[] = [];
    for (const b of sub) {
        const time = Math.floor(b.time / bucketMs) * bucketMs;
        const cur = out[out.length - 1];
        if (!cur || cur.time !== time) {
            out.push({ time, open: b.open, high: b.high, low: b.low, close: b.close, volume: b.volume ?? 0 });
        } else {
            cur.high = Math.max(cur.high, b.high);
            cur.low = Math.min(cur.low, b.low);
            cur.close = b.close;
            cur.volume = (cur.volume ?? 0) + (b.volume ?? 0);
        }
    }
    return out;
}

/** The largest native minute timeframe that evenly divides `minutes`, or null. */
function subTimeframe(minutes: number): number | null {
    for (let i = NATIVE_MINUTES.length - 1; i >= 0; i--) {
        const m = NATIVE_MINUTES[i]!;
        if (m < minutes && minutes % m === 0) return m;
    }
    return null;
}

/** The longest `from`–`to` window {@link windowParams} sends as a forward request. */
const FORWARD_WINDOW_BARS = 10_000;

/**
 * The request for a range. A `from`–`to` window on a minute timeframe goes out as "the first
 * bars from `from`", and `to` is applied to the answer: the terminal answers a window that lies
 * before its oldest bar only after waiting out a history download that never comes (seconds,
 * and the bridge serves one request at a time), while the bars from `from` on reach the
 * present, so that answer comes at once.
 */
function windowParams(tf: string, range: BarRange): { from?: number; to?: number; limit?: number } {
    const minutes = Number(tf);
    if (range.from != null && range.from > 0 && range.to != null && Number.isInteger(minutes)) {
        // One spare bar: a daylight-saving shift of the broker's clock can bring two bars closer.
        const fit = Math.floor((range.to - range.from) / (minutes * 60_000)) + 2;
        if (fit <= FORWARD_WINDOW_BARS) return { from: range.from, limit: Math.min(fit, range.limit ?? fit) };
    }
    return { from: range.from, to: range.to, limit: range.limit };
}

const streamKey = (symbol: string, tf: string): string => `${symbol}\u0000${tf}`;
const sleep = (ms: number): Promise<void> => new Promise((r) => setTimeout(r, ms));

/**
 * MetaTrader 5 market data, through the ZentraBridge Expert Advisor and the bridge
 * built into Zentra. Serves every symbol the terminal's broker lists, history
 * from the terminal's own database, and live bars as the terminal receives ticks.
 *
 *   chart.data.registerProvider('mt5', new Mt5Provider());
 *
 * Bar times are UTC; the Expert Advisor converts from the broker's server time.
 * Daily and longer bars keep the broker's calendar date.
 */
export class Mt5Provider implements DataProvider {
    private readonly url: string;
    private readonly requestTimeoutMs: number;
    private readonly terminalWaitMs: number;
    private readonly WebSocketCtor: (new (url: string) => WebSocketLike) | undefined;

    private ws: WebSocketLike | null = null;
    private state: Mt5Status = { bridge: false, terminal: false };
    private nextId = 0;
    private readonly pending = new Map<number, Pending>();
    private readonly streams = new Map<string, Stream>();
    private readonly statusListeners = new Set<(status: Mt5Status) => void>();
    private readonly accountListeners = new Set<(status: Mt5Status) => void>();
    /** `login@server` of the last logged-in account seen; null before the first. */
    private account: string | null = null;
    private readonly terminalWaiters = new Set<() => void>();
    private reconnectTimer: ReturnType<typeof setTimeout> | null = null;
    private reconnectDelay = RECONNECT_MIN_MS;
    private symbolsPromise: Promise<SymbolDescriptor[]> | null = null;
    /** Upper-cased ticker → the terminal's own spelling. */
    private readonly canonical = new Map<string, string>();
    private disposed = false;
    private readonly expertAdvisor: string;

    constructor(options: Mt5ProviderOptions = {}) {
        this.url = options.url ?? DEFAULT_MT5_BRIDGE_URL;
        this.requestTimeoutMs = options.requestTimeoutMs ?? 120_000;
        this.terminalWaitMs = options.terminalWaitMs ?? 30_000;
        this.WebSocketCtor = options.WebSocket ?? (globalThis.WebSocket as unknown as (new (url: string) => WebSocketLike) | undefined);
        this.expertAdvisor = options.expertAdvisor ?? 'ZentraBridge';
    }

    info(): ProviderInfo {
        return {
            name: 'mt5',
            displayName: 'MetaTrader 5',
            requiresApiKey: false,
            supportedTimeframes: SUPPORTED_TIMEFRAMES,
            capabilities: { enumerate: true, stream: true, symbolInfo: true },
        };
    }

    /** The current bridge and terminal state. */
    get status(): Mt5Status {
        return this.state;
    }

    /** Calls `cb` whenever the bridge or terminal connects or disconnects. */
    onStatusChange(cb: (status: Mt5Status) => void): Unsubscribe {
        this.statusListeners.add(cb);
        this.connect();
        return () => this.statusListeners.delete(cb);
    }

    /**
     * Calls `cb` when the terminal logs in to a different account than before. The symbol
     * list is re-read for the new account; history fetched before the switch is stale, so
     * re-register the provider and reload the charts (`chart.setMarket({ reload: true })`).
     */
    onAccountChange(cb: (status: Mt5Status) => void): Unsubscribe {
        this.accountListeners.add(cb);
        this.connect();
        return () => this.accountListeners.delete(cb);
    }

    async getBars(ticker: string, timeframe: string, range: BarRange): Promise<OHLCV[]> {
        const symbol = this.resolveTicker(ticker);
        const tf = normalizeTf(timeframe);
        if (NATIVE.has(tf)) {
            return this.fetchBars(symbol, tf, range).catch((err: unknown) => {
                if (err instanceof Mt5Error && err.code === 'unsupported-timeframe' && tf.endsWith('S')) {
                    throw new Mt5Error('unsupported-timeframe', `The ${timeframe} timeframe needs ZentraBridge 1.14 or later: update the Expert Advisor in MetaTrader 5`);
                }
                throw err;
            });
        }
        const minutes = /^\d+$/.test(tf) ? Number(tf) : NaN;
        const sub = subTimeframe(minutes);
        if (sub == null) throw new Mt5Error('unsupported-timeframe', `MetaTrader 5 does not serve the ${timeframe} timeframe`);
        const factor = minutes / sub;
        const subRange: BarRange = { ...range, limit: range.limit != null ? (range.limit + 1) * factor : undefined };
        const bars = aggregate(await this.fetchBars(symbol, String(sub), subRange), minutes * 60_000);
        // Extra sub-bars cover a partial oldest bucket; keep the answer at the asked size.
        return range.limit != null && range.from == null ? bars.slice(-range.limit) : bars;
    }

    listSymbols(): Promise<SymbolDescriptor[]> {
        if (!this.symbolsPromise) {
            this.symbolsPromise = this.request<RawSymbol[]>('symbols', {})
                .then((list) => {
                    for (const s of list) this.canonical.set(s.ticker.toUpperCase(), s.ticker);
                    return list.map((s) => ({ ticker: s.ticker, description: s.description || undefined, type: s.type || undefined }));
                })
                .catch((err: unknown) => {
                    this.symbolsPromise = null;
                    throw err;
                });
        }
        return this.symbolsPromise;
    }

    resolveSymbolIcon(symbol: SymbolDescriptor): string | undefined {
        return mt5SymbolIcon(symbol);
    }

    async getSymbolInfo(ticker: string): Promise<SymbolInfo | undefined> {
        let info: RawInfo;
        try {
            info = await this.request<RawInfo>('info', { symbol: this.resolveTicker(ticker) });
        } catch (err) {
            if (err instanceof Mt5Error && err.code === 'unknown-symbol') return undefined;
            throw err;
        }
        const mintick = info.tickSize && info.tickSize > 0 ? info.tickSize : 10 ** -info.digits;
        return {
            ticker,
            tickerid: `MT5:${info.ticker}`,
            description: info.description || info.ticker,
            type: info.type,
            basecurrency: info.currencyBase || undefined,
            currency: info.currencyProfit || undefined,
            mintick,
            pricescale: 10 ** info.digits,
            // shortcut: the spread when the symbol was first looked up, not live; send it with each tick if the ask line must follow it.
            ...(typeof info.spread === 'number' && info.spread > 0 ? { spread: info.spread } : {}),
            timezone: 'Etc/UTC',
        };
    }

    subscribe(ticker: string, timeframe: string, onBar: (bar: OHLCV) => void): Unsubscribe {
        const symbol = this.resolveTicker(ticker);
        const tf = normalizeTf(timeframe);
        if (!NATIVE.has(tf)) return this.pollAggregated(symbol, tf, onBar);
        const key = streamKey(symbol, tf);
        let stream = this.streams.get(key);
        if (!stream) {
            stream = { symbol, tf, listeners: new Set() };
            this.streams.set(key, stream);
            this.connect();
            this.send({ op: 'subscribe', symbol, tf });
        }
        stream.listeners.add(onBar);
        return () => {
            const s = this.streams.get(key);
            if (!s || !s.listeners.delete(onBar) || s.listeners.size > 0) return;
            this.streams.delete(key);
            this.send({ op: 'unsubscribe', symbol, tf });
        };
    }

    /** Sends one request to the terminal over this provider's connection ({@link Mt5Trading} builds on it). */
    call<T>(op: string, params: Record<string, unknown> = {}): Promise<T> {
        return this.request<T>(op, params);
    }

    /** Closes the bridge connection and stops reconnecting. */
    dispose(): void {
        this.disposed = true;
        if (this.reconnectTimer) clearTimeout(this.reconnectTimer);
        this.reconnectTimer = null;
        this.streams.clear();
        const ws = this.ws;
        this.ws = null;
        ws?.close();
        this.failPending(new Mt5Error('disposed', 'The MetaTrader 5 provider was disposed'));
    }

    private resolveTicker(ticker: string): string {
        const t = ticker.trim();
        return this.canonical.get(t.toUpperCase()) ?? t;
    }

    private async fetchBars(symbol: string, tf: string, range: BarRange): Promise<OHLCV[]> {
        const params = windowParams(tf, range);
        if (params.to == null || range.limit != null || params.from == null || !Number.isInteger(Number(tf))) return this.requestBars(symbol, tf, params, range);
        // The bridge answers one request with at most its bar cap, the newest bars of the window:
        // a long window goes out as forward pages instead, each answered at once.
        const to = params.to;
        const bars: OHLCV[] = [];
        for (let from = params.from; ; ) {
            const page = await this.requestBars(symbol, tf, { from, limit: FORWARD_WINDOW_BARS }, {});
            for (const b of page) if (b.time >= from && b.time <= to) bars.push(b);
            const last = page[page.length - 1];
            if (!last || page.length < FORWARD_WINDOW_BARS || last.time >= to || last.time < from) return bars;
            from = last.time + 1;
        }
    }

    private async requestBars(symbol: string, tf: string, params: ReturnType<typeof windowParams>, range: BarRange): Promise<OHLCV[]> {
        const retries = tf.endsWith('S') ? TICK_HISTORY_RETRIES : HISTORY_RETRIES;
        for (let attempt = 0; ; attempt++) {
            try {
                const rows = await this.request<Mt5BarRow[]>('bars', { symbol, tf, ...params });
                const bars = dedupeSorted(rows.map(rowToBar));
                return params.to == null && range.to != null ? bars.filter((b) => b.time <= range.to!) : bars;
            } catch (err) {
                if (!(err instanceof Mt5Error) || err.code !== 'history-loading' || attempt >= retries) throw err;
                await sleep(HISTORY_RETRY_MS);
            }
        }
    }

    private pollAggregated(symbol: string, tf: string, onBar: (bar: OHLCV) => void): Unsubscribe {
        let stopped = false;
        let busy = false;
        const timer = setInterval(() => {
            if (busy) return;
            busy = true;
            this.getBars(symbol, tf, { limit: 2 })
                .then((bars) => {
                    // The previous bucket too: it may have closed since the last poll, with
                    // trades the chart has not seen. The chart ignores it once it has moved on.
                    if (!stopped) for (const b of bars) onBar(b);
                })
                .catch(() => {})
                .finally(() => { busy = false; });
        }, AGGREGATE_POLL_MS);
        return () => {
            stopped = true;
            clearInterval(timer);
        };
    }

    private async request<T>(op: string, params: Record<string, unknown>): Promise<T> {
        await this.waitForTerminal();
        return new Promise<T>((resolve, reject) => {
            const id = ++this.nextId;
            const timer = setTimeout(() => {
                this.pending.delete(id);
                reject(new Mt5Error('timeout', `MetaTrader 5 did not answer "${op}" in time`));
            }, this.requestTimeoutMs);
            this.pending.set(id, { resolve: resolve as (data: unknown) => void, reject, timer });
            if (!this.send({ id, op, ...params })) {
                clearTimeout(timer);
                this.pending.delete(id);
                reject(new Mt5Error('bridge-offline', 'Zentra’s MetaTrader 5 bridge is not reachable'));
            }
        });
    }

    private waitForTerminal(): Promise<void> {
        if (this.state.terminal) return Promise.resolve();
        this.connect();
        return new Promise<void>((resolve, reject) => {
            const done = (): void => {
                clearTimeout(timer);
                this.terminalWaiters.delete(done);
                resolve();
            };
            const timer = setTimeout(() => {
                this.terminalWaiters.delete(done);
                reject(new Mt5Error('terminal-offline', `MetaTrader 5 is not connected. Attach the ${this.expertAdvisor} Expert Advisor to a chart in the terminal.`));
            }, this.terminalWaitMs);
            this.terminalWaiters.add(done);
        });
    }

    private send(msg: Record<string, unknown>): boolean {
        if (!this.ws || this.ws.readyState !== 1) return false;
        this.ws.send(JSON.stringify(msg));
        return true;
    }

    private connect(): void {
        if (this.disposed || this.ws || this.reconnectTimer || !this.WebSocketCtor) return;
        let ws: WebSocketLike;
        try {
            ws = new this.WebSocketCtor(this.url);
        } catch {
            this.scheduleReconnect();
            return;
        }
        this.ws = ws;
        // The bridge reports its terminal state as its first message; status changes wait for it.
        ws.onopen = () => {
            this.reconnectDelay = RECONNECT_MIN_MS;
            for (const s of this.streams.values()) this.send({ op: 'subscribe', symbol: s.symbol, tf: s.tf });
        };
        ws.onmessage = (ev) => {
            if (typeof ev.data === 'string') this.onMessage(ev.data);
        };
        ws.onerror = () => {};
        ws.onclose = () => {
            if (this.ws !== ws) return;
            this.ws = null;
            this.failPending(new Mt5Error('bridge-offline', 'Lost the connection to Zentra’s MetaTrader 5 bridge'));
            this.setStatus({ bridge: false, terminal: false });
            this.scheduleReconnect();
        };
    }

    private scheduleReconnect(): void {
        if (this.disposed || this.reconnectTimer) return;
        this.reconnectTimer = setTimeout(() => {
            this.reconnectTimer = null;
            this.connect();
        }, this.reconnectDelay);
        this.reconnectDelay = Math.min(this.reconnectDelay * 2, RECONNECT_MAX_MS);
    }

    private onMessage(text: string): void {
        let msg: { ev?: string; id?: number; ok?: boolean; data?: unknown; error?: string; message?: string; terminal?: boolean; hello?: { server?: string; company?: string; login?: number; connected?: boolean }; symbol?: string; tf?: string; bar?: Mt5BarRow };
        try {
            msg = JSON.parse(text);
        } catch {
            return;
        }
        if (msg.ev === 'status') {
            const hello = msg.hello;
            this.setStatus({ bridge: true, terminal: !!msg.terminal, server: hello?.server, company: hello?.company, login: hello?.login });
            // A hello sent while the terminal is still logging in names no account yet.
            if (msg.terminal && hello?.connected !== false) this.trackAccount(`${hello?.login ?? ''}@${hello?.server ?? ''}`);
            if (msg.terminal) for (const wake of [...this.terminalWaiters]) wake();
        } else if (msg.ev === 'bar') {
            const stream = this.streams.get(streamKey(msg.symbol ?? '', msg.tf ?? ''));
            if (!stream || !Array.isArray(msg.bar)) return;
            const bar = rowToBar(msg.bar);
            for (const listener of [...stream.listeners]) listener(bar);
        } else if (typeof msg.id === 'number') {
            const p = this.pending.get(msg.id);
            if (!p) return;
            clearTimeout(p.timer);
            this.pending.delete(msg.id);
            if (msg.ok) p.resolve(msg.data);
            else p.reject(new Mt5Error(msg.error ?? 'error', msg.message ?? 'MetaTrader 5 request failed'));
        }
    }

    private trackAccount(account: string): void {
        const prev = this.account;
        this.account = account;
        if (prev === null || prev === account) return;
        // The symbol list and its spellings belong to the old account's broker.
        this.symbolsPromise = null;
        this.canonical.clear();
        for (const cb of [...this.accountListeners]) cb(this.state);
    }

    private failPending(err: Mt5Error): void {
        for (const p of this.pending.values()) {
            clearTimeout(p.timer);
            p.reject(err);
        }
        this.pending.clear();
    }

    private setStatus(next: Mt5Status): void {
        const prev = this.state;
        this.state = next;
        if (prev.bridge === next.bridge && prev.terminal === next.terminal && prev.server === next.server && prev.login === next.login) return;
        for (const cb of [...this.statusListeners]) cb(next);
    }
}
