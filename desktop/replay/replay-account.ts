import { registerIcon, registerSidePanel, registerStatePersistence } from '../../src/plugin';
import type { WorkspaceWidgetContext } from '../../src/workspace';
import type { Vela } from '../../src/Vela';
import type { OHLCV } from '../../src/core/model/ohlcv';
import { createInput } from '@luxalgo/vela-ui/input';
import { createSwitch } from '@luxalgo/vela-ui/switch';
import { timeframeToMs } from '../../src/data/timeframe';
import { PaperAccount, type ClosedTrade } from './paper';
import { createPaperFeed, type TradeRouter } from '../trading/trade-route';
import { chartSymbol } from '../trading/trade-feed';
import { injectStyles } from '../../src/ui';
import { money } from '../lib/format';
import { attrs, el } from '../lib/dom';
import { createEmitter } from '../lib/emitter';

// The replay's demo account: each replay session in a tab trades on a fresh account, at the
// starting balance set before the session began, optionally under prop firm rules. The
// Account panel shows the session's balance, results and order history.

export const ACCOUNT_STATE_KEY = 'desktop.replay-account';
/** Set on a workspace root while its replay is open: the Account panel shows only then. */
export const REPLAY_OPEN_ATTR = 'data-vd-replay';
const PANEL_ID = 'desktop.account';
const DEFAULT_BALANCE = 1_000;

interface Settings {
    balance: number;
    prop: boolean;
    /** Spread in points by symbol (upper case), in place of the terminal's current one. */
    spreads: Record<string, number>;
}

interface Session {
    account: PaperAccount;
    feed: ReturnType<typeof createPaperFeed>;
    /** Trading on the replay right now; false once it ended (its results stay on view). */
    live: boolean;
    stop: () => void;
    /** Start the session over on the tab's current settings (only before its first order). */
    reset: () => void;
    /** Catch-ups still fetching, and the bars the replay revealed meanwhile: an account only moves
     *  forward in time, so those play after the bars they skipped. */
    catching: number;
    held: Array<[symbol: string, bar: OHLCV]>;
}

/** A session that has not traded yet: its balance and rules can still change. */
const untouched = (s: Session): boolean => s.account.history.length === 0 && s.account.positions.length === 0 && s.account.orders.length === 0;

/** Each tab's settings and its latest session, by workspace root. */
const settings = new WeakMap<Element, Settings>();
const sessions = new WeakMap<Element, Session>();
const changes = createEmitter();
const changed = changes.emit;

const settingsOf = (host: Element): Settings => settings.get(host) ?? { balance: DEFAULT_BALANCE, prop: false, spreads: {} };

/** `symbol`'s spread set for `host`'s tab, in price units; undefined follows the terminal. */
const customSpread = (host: Element, symbol: string, digits: number): number | undefined => {
    const points = settingsOf(host).spreads[symbol.toUpperCase()];
    return points == null ? undefined : points / 10 ** digits;
};

/** Spreads that a saved workspace holds: whole points, zero or more. */
function readSpreads(raw: unknown): Record<string, number> {
    const out: Record<string, number> = {};
    if (!raw || typeof raw !== 'object') return out;
    for (const [symbol, v] of Object.entries(raw)) if (typeof v === 'number' && Number.isInteger(v) && v >= 0) out[symbol.toUpperCase()] = v;
    return out;
}

/** Bars of `chart`'s market from its provider, oldest first (the replay hides them from the chart). */
async function barsOf(chart: Vela, range: { from?: number; to: number; limit?: number }): Promise<OHLCV[]> {
    const symbol = chart.market.symbol ?? '';
    const resolved = chart.data.resolve(symbol);
    const provider = resolved ? chart.data.providerInstance(resolved.provider) : undefined;
    if (!resolved || !provider) return [];
    try {
        return await provider.getBars(resolved.ticker, chart.market.timeframe ?? '60', range);
    } catch {
        return [];
    }
}

/**
 * Follow the replay of `ctx`'s tab: a replay that starts opens a session on a new demo account
 * and routes the tab's trading to it; seeking forward plays the skipped bars through it; the
 * replay's end closes the session. After `restart`, the next start opens a fresh session (the
 * account cannot follow the replay back in time); `stop` stops following.
 */
export function followReplay(ctx: WorkspaceWidgetContext, router: TradeRouter): { stop: () => void; restart: () => void } {
    const host = ctx.host;
    let session: Session | null = null;
    /** The next start replaces the session. It stays open until then: closing it earlier would
     *  route the tab's trading to the terminal while the tab still replays. */
    let fresh = false;
    let offBars: Array<() => void> = [];
    let unwatch: Array<() => void> = [];

    /** The chart each symbol trades on: its finest timeframe, so a coarser chart's forming bar
     *  never replays prices the finer one already did. */
    const tradedCharts = (): Map<string, Vela> => {
        const out = new Map<string, Vela>();
        for (const cell of ctx.cells) {
            const symbol = chartSymbol(cell.chart);
            const have = out.get(symbol);
            if (!have || timeframeToMs(cell.chart.market.timeframe ?? '60') < timeframeToMs(have.market.timeframe ?? '60')) out.set(symbol, cell.chart);
        }
        return out;
    };

    const play = (account: PaperAccount, symbol: string, bars: readonly OHLCV[]): void => {
        for (const bar of bars) account.bar(symbol, bar);
    };

    /** Catch the account up to where every traded chart stands now. */
    const catchUp = async (s: Session): Promise<void> => {
        const charts = tradedCharts();
        s.catching += 1;
        try {
            await Promise.all(
                [...charts].map(async ([symbol, chart]) => {
                    const to = chart.replay.state.cursorTime;
                    if (to == null) return;
                    const last = s.account.lastBarTime(symbol);
                    // A fresh symbol needs only its latest price; a known one, every bar since.
                    const bars = last == null ? await barsOf(chart, { to, limit: 1 }) : to > last ? await barsOf(chart, { from: last + 1, to }) : [];
                    play(s.account, symbol, bars.filter((b) => b.time <= to));
                }),
            );
        } finally {
            if (--s.catching === 0) for (const [symbol, bar] of s.held.splice(0)) s.account.bar(symbol, bar);
        }
        s.feed.changed();
    };

    const listen = (s: Session): void => {
        for (const off of offBars) off();
        for (const off of unwatch) off();
        unwatch = [...tradedCharts().keys()].map((symbol) => router.live.watch(symbol));
        offBars = ctx.cells.flatMap(({ chart }) => [
            chart.on('bar', (bar) => {
                // Only bars the replay reveals: a chart switching timeframe or symbol mid-replay
                // passes live ticks until its replay resumes, and those are today's prices.
                const st = chart.replay.state;
                if (!s.live || st.cursorTime == null || bar.time > st.cursorTime) return;
                // The chart's symbol now, and only its finest chart: it may have switched since.
                const symbol = chartSymbol(chart);
                if (tradedCharts().get(symbol) !== chart) return;
                if (s.catching > 0) return void s.held.push([symbol, bar]);
                s.account.bar(symbol, bar);
                s.feed.changed();
            }),
            // A chart rejoining the replay (after a switch) starts from its own place in time.
            chart.on('replay:start', () => {
                if (!s.live) return;
                for (const off of unwatch) off();
                unwatch = [...tradedCharts().keys()].map((symbol) => router.live.watch(symbol));
                void catchUp(s);
            }),
        ]);
    };

    const end = (): void => {
        for (const off of offBars) off();
        for (const off of unwatch) off();
        offBars = [];
        unwatch = [];
        if (session) session.live = false;
        session = null;
        router.setPaper(host, null);
        changed();
    };

    const offs = [
        ctx.replay.on('replay:start', () => {
            if (fresh && session) {
                if (!untouched(session)) ctx.toast('The demo account starts over from the new replay position.', 'info');
                end();
            }
            fresh = false;
            if (!session) {
                const open = (s: Session): void => {
                    const cfg = settingsOf(host);
                    s.account = new PaperAccount({ balance: cfg.balance, prop: cfg.prop });
                    s.feed = createPaperFeed(s.account, router.live, (symbol, digits) => customSpread(host, symbol, digits));
                    router.setPaper(host, s.feed);
                };
                const s = { live: true, stop: end, catching: 0, held: [] as Session['held'] } as Session;
                s.reset = () => {
                    if (!s.live || !untouched(s)) return;
                    open(s);
                    void catchUp(s);
                    changed();
                };
                open(s);
                session = s;
                sessions.set(host, s);
                changed();
            }
            listen(session);
            void catchUp(session);
        }),
        ctx.replay.on('replay:end', end),
    ];
    return {
        restart: () => {
            fresh = true;
        },
        stop: () => {
            for (const off of offs) off();
            end();
        },
    };
}

const STYLE = `
.vra { display:flex; flex-direction:column; gap:10px; padding:14px; box-sizing:border-box; font:13px/1.4 var(--vela-font, sans-serif); color:var(--vela-fg); font-variant-numeric:tabular-nums;
    --vra-warn:#e3a13b; }
/* The state badge sits in the panel header, outside the body, so it takes the tones too. */
.vra, .vra-badge {
    /* Gains and losses as text: the candle colors pulled toward the ink, so they read on the panel. */
    --vra-pos:color-mix(in srgb, var(--vela-up) 65%, var(--vela-fg-bright)); --vra-neg:color-mix(in srgb, var(--vela-down) 70%, var(--vela-fg-bright));
    --vra-pos-bg:color-mix(in srgb, var(--vela-up) 14%, var(--vela-surface-elev)); --vra-neg-bg:color-mix(in srgb, var(--vela-down) 14%, var(--vela-surface-elev)); }
.vra [hidden] { display:none; }
.vra-cap { font-size:11px; color:var(--vela-fg-muted); }
.vra-card { display:flex; flex-direction:column; padding:12px; border-radius:10px; background:var(--vela-surface-sunken); }
.vra-card .vra-cap { font-size:12px; }
.vra-badge { padding:2px 8px; border-radius:999px; background:var(--vela-active); color:var(--vela-fg-bright); font-size:11px; white-space:nowrap; }
.vra-badge[data-state=live] { background:var(--vra-pos-bg); color:var(--vra-pos); }
.vra-badge[data-state=closed] { background:var(--vra-neg-bg); color:var(--vela-danger); }
.vra-value { display:flex; align-items:baseline; gap:8px; }
.vra-equity { font-size:24px; font-weight:500; line-height:1.25; color:var(--vela-fg-bright); }
.vra-unit { font-size:12px; color:var(--vela-fg-muted); }
.vra-sub { display:flex; flex-wrap:wrap; gap:0 4px; font-size:12px; color:var(--vela-fg-muted); }
.vra .vra-gain { color:var(--vra-pos); }
.vra .vra-loss { color:var(--vra-neg); }
.vra-curve { display:block; width:100%; height:40px; margin-top:6px; overflow:visible; }
.vra-curve polyline { fill:none; stroke:var(--vela-fg-muted); stroke-width:2; stroke-linejoin:round; stroke-linecap:round; }
.vra-curve[data-tone=gain] polyline { stroke:var(--vra-pos); }
.vra-curve[data-tone=loss] polyline { stroke:var(--vra-neg); }
.vra-curve line { stroke:var(--vela-border-strong, var(--vela-border)); stroke-width:1; stroke-dasharray:3 3; }
.vra-alert { margin-top:4px; color:var(--vela-danger); font-size:11.5px; }
.vra-empty { margin:0; color:var(--vela-fg-muted); }
.vra-tiles { display:grid; grid-template-columns:1fr 1fr; gap:8px; }
.vra-tile { display:flex; flex-direction:column; min-width:0; padding:8px 10px; border:1px solid var(--vela-border); border-radius:8px; }
.vra-tile > b { font-size:13px; font-weight:500; line-height:1.4; color:var(--vela-fg-bright); white-space:nowrap; overflow:hidden; text-overflow:ellipsis; }
.vra-tile small { margin-left:4px; font-size:11px; font-weight:400; color:var(--vela-fg-muted); }
.vra-bar { height:5px; margin-top:4px; border-radius:3px; background:var(--vela-border); overflow:hidden; }
.vra-tile .vra-bar { height:3px; border-radius:2px; }
.vra-bar > i { display:block; width:0; height:100%; border-radius:inherit; background:var(--vra-pos); transition:width .2s ease-out, background-color .2s; }
.vra-bar[data-level=warn] > i { background:var(--vra-warn); }
.vra-bar[data-level=high] > i { background:var(--vela-danger); }
.vra details > summary { display:flex; align-items:center; gap:6px; padding:2px 0; border-radius:4px; color:var(--vela-fg-muted); font-size:12px; list-style:none; cursor:pointer; user-select:none; transition:color .12s; }
.vra details > summary::-webkit-details-marker { display:none; }
.vra details > summary::before { content:''; width:5px; height:5px; margin:0 3px 0 1px; border-right:1.5px solid currentColor; border-bottom:1.5px solid currentColor; rotate:-45deg; transition:rotate .15s; }
.vra details[open] > summary::before { rotate:45deg; }
.vra details > summary:hover { color:var(--vela-fg-bright); }
.vra details > summary:focus-visible { outline:none; box-shadow:0 0 0 2px var(--vela-focus); }
.vra-rows { display:flex; flex-direction:column; padding-top:2px; font-size:12px; }
.vra-row { display:flex; align-items:center; justify-content:space-between; gap:8px; min-height:24px; }
.vra-row > span:first-child { color:var(--vela-fg-muted); }
.vra-row > b { font-weight:500; color:var(--vela-fg-bright); }
.vra-note { color:var(--vela-fg-muted); font-size:11px; }
.vra-limits { display:flex; flex-direction:column; gap:8px; font-size:12px; }
.vra-meter > div:first-child { display:flex; justify-content:space-between; gap:8px; }
.vra-meter > div:first-child > span { color:var(--vela-fg-muted); }
.vra-meter > div:first-child > b { font-weight:400; color:var(--vela-fg); }
.vra-flags { margin:4px 0 0; padding:0 0 0 14px; font-size:11.5px; }
.vra-flags li + li { margin-top:3px; }
.vra-hist { display:flex; flex-direction:column; gap:4px; max-height:280px; margin-top:4px; overflow:auto; }
.vra-trade { display:grid; grid-template-columns:auto minmax(0, 1fr) auto; align-items:center; gap:8px; padding:6px 8px; border:1px solid var(--vela-border); border-radius:8px; }
.vra-side { padding:1px 6px; border-radius:4px; font-size:11px; }
.vra-side[data-side=buy] { background:var(--vra-pos-bg); color:var(--vra-pos); }
.vra-side[data-side=sell] { background:var(--vra-neg-bg); color:var(--vra-neg); }
.vra-trade > span:nth-child(2) { display:flex; flex-direction:column; min-width:0; color:var(--vela-fg-bright); }
.vra-trade small { color:var(--vela-fg-muted); font-size:11px; white-space:nowrap; overflow:hidden; text-overflow:ellipsis; }
.vra-trade > b { font-weight:500; }
.vra-setup { padding-top:10px; border-top:1px solid var(--vela-border); }
.vra-chips { display:flex; flex-wrap:wrap; gap:4px; padding:6px 0 2px; }
.vra-chips button { padding:3px 8px; border:1px solid var(--vela-border); border-radius:999px; background:transparent; color:var(--vela-fg); font:inherit; font-size:11px; cursor:pointer; transition:border-color .12s, color .12s, background-color .12s; }
.vra-chips button:hover:not(:disabled) { border-color:var(--vela-border-strong, var(--vela-border)); color:var(--vela-fg-bright); }
.vra-chips button[data-custom] { border-style:dashed; border-color:var(--vela-border-strong, var(--vela-border)); }
.vra-chips button[aria-pressed=true] { border-color:transparent; background:var(--vela-fg-bright); color:var(--vela-surface-elev); }
.vra-chips button:disabled { opacity:.5; cursor:default; }
.vra-chips button:focus-visible { outline:none; box-shadow:0 0 0 2px var(--vela-focus); }
@media (prefers-reduced-motion: reduce) { .vra *, .vra *::before { transition:none !important; } }
`;

/** Hides the Account panel's toggle while the tab's replay is closed: the panel only follows a replay. */
const GATE_STYLE = `.vela-workspace:not([${REPLAY_OPEN_ATTR}]) [data-panel-id='${PANEL_ID}'] { display:none; }`;

const signed = (v: number): string => `${v > 0 ? '+' : v < 0 ? '−' : ''}${money(Math.abs(v))}`;
const tone = (v: number): string => (v > 0 ? 'vra-gain' : v < 0 ? 'vra-loss' : '');
const when = (t: number): string => new Intl.DateTimeFormat(undefined, { timeZone: 'UTC', month: 'short', day: 'numeric', hour: '2-digit', minute: '2-digit', hourCycle: 'h23' }).format(t);
const REASON: Record<string, string> = { close: 'Closed', sl: 'SL', tp: 'TP', limit: 'Loss limit' };
/** The starting balances a click picks; any other amount is a custom one. */
const BALANCE_PRESETS = [1_000, 5_000, 10_000, 50_000, 100_000];
const SVG_NS = 'http://www.w3.org/2000/svg';

/** Write `text` (and a class) only when it changed: the panel updates on every replayed tick. */
function put(node: HTMLElement, text: string, className?: string): void {
    if (node.textContent !== text) node.textContent = text;
    if (className !== undefined && node.className !== className) node.className = className;
}

/** How full a loss-limit meter is: calm, a warning, or close to the limit. */
const level = (used: number): string => (used >= 0.8 ? 'high' : used >= 0.5 ? 'warn' : '');

/**
 * The session's balance after each closed trade, for the equity curve, starting from the
 * starting balance. Fewer than two points draw no curve.
 */
export function balancePoints(start: number, history: readonly ClosedTrade[]): number[] {
    let balance = start;
    // History is kept in close order already; the sort keeps that true for any caller.
    return [start, ...[...history].sort((a, b) => a.closeTime - b.closeTime).map((t) => (balance += t.profit))];
}

/** `values` as polyline points in a 100 × 40 box, with `base` (the starting balance) inside it. */
function curvePoints(values: readonly number[], base: number): { points: string; baseY: number } {
    const lo = Math.min(base, ...values);
    const hi = Math.max(base, ...values);
    const y = (v: number): number => 3 + ((hi - v) / (hi - lo || 1)) * 34;
    const points = values.map((v, i) => `${((i / (values.length - 1)) * 100).toFixed(2)},${y(v).toFixed(2)}`).join(' ');
    return { points, baseY: y(base) };
}

/** The Account panel and the replay settings each tab saves with its workspace. */
export function registerReplayAccount(router: TradeRouter): void {
    registerStatePersistence({
        key: ACCOUNT_STATE_KEY,
        scope: 'global',
        serialize: (ctx) => settings.get(ctx.host),
        restore: (payload, ctx) => {
            const p = payload as Partial<Settings> | null;
            if (!p || typeof p !== 'object') return;
            settings.set(ctx.host, { balance: Number(p.balance) > 0 ? Number(p.balance) : DEFAULT_BALANCE, prop: p.prop === true, spreads: readSpreads(p.spreads) });
        },
    });
    injectStyles('vela-account-gate', GATE_STYLE);
    registerIcon('desktop-account', '<svg viewBox="0 0 16 16" width="1em" height="1em" fill="none" stroke="currentColor" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round"><rect x="2" y="3" width="12" height="10" rx="2"/><path d="M2 6.5h12M5 10h2.5"/></svg>');
    registerSidePanel({
        id: PANEL_ID,
        title: 'Account',
        icon: 'desktop-account',
        width: 300,
        resizable: true,
        minWidth: 260,
        mount(ctx, body, header) {
            injectStyles('vela-account-style', STYLE);
            const host = ctx.host;
            const root = el('div', 'vra');

            // ── the account at a glance: equity, the session's result, its curve, its state ──
            // The session's state, and Prop under prop firm rules, beside the panel's title.
            const state = el('span', 'vra-badge');
            header.slot.append(state);
            const equity = el('b', 'vra-equity');
            const net = el('span');
            const open = el('span');
            const curve = document.createElementNS(SVG_NS, 'svg');
            curve.classList.add('vra-curve');
            attrs(curve, { viewBox: '0 0 100 40', preserveAspectRatio: 'none', 'aria-hidden': 'true' });
            const baseLine = attrs(document.createElementNS(SVG_NS, 'line'), { x1: '0', x2: '100', 'vector-effect': 'non-scaling-stroke' });
            const line = attrs(document.createElementNS(SVG_NS, 'polyline'), { 'vector-effect': 'non-scaling-stroke' });
            curve.append(baseLine, line);
            const alert = el('div', 'vra-alert');
            const head = el(
                'div',
                'vra-card',
                el('span', 'vra-cap', 'Equity'),
                el('div', 'vra-value', equity, el('span', 'vra-unit', 'USD')),
                el('div', 'vra-sub', net, open),
                curve,
                alert,
            );
            const empty = el('p', 'vra-empty', 'Start a bar replay to trade on the demo account.');

            const tile = (label: string): { root: HTMLElement; value: HTMLElement; note: HTMLElement } => {
                const value = el('span');
                const note = el('small');
                return { root: el('div', 'vra-tile', el('span', 'vra-cap', label), el('b', '', value, note)), value, note };
            };
            const trades = tile('Trades');
            const winRate = tile('Win rate');
            const winFill = el('i');
            winRate.root.append(el('div', 'vra-bar', winFill));
            const factor = tile('Profit factor');
            const drawdown = tile('Max drawdown');
            const stats = el('div', 'vra-tiles', trades.root, winRate.root, factor.root, drawdown.root);

            const row = (label: string): { root: HTMLElement; value: HTMLElement } => {
                const value = el('b');
                return { root: el('div', 'vra-row', el('span', '', label), value), value };
            };
            const fold = (title: string, ...children: HTMLElement[]): { root: HTMLDetailsElement; summary: HTMLElement } => {
                const summary = el('summary', '', title);
                return { root: el('details', '', summary, el('div', 'vra-rows', ...children)), summary };
            };

            // ── the rest of the numbers, a click away ──
            const balanceNow = row('Balance');
            const freeMargin = row('Free margin');
            const expectancy = row('Expectancy');
            const averages = row('Avg win / loss');
            const leverage = row('Leverage');
            const more = fold('More', balanceNow.root, freeMargin.root, expectancy.root, averages.root, leverage.root);

            // ── prop firm limits ──
            const meter = (label: string): { root: HTMLElement; left: HTMLElement; bar: HTMLElement; fill: HTMLElement } => {
                const left = el('b');
                const fill = el('i');
                const bar = el('div', 'vra-bar', fill);
                return { root: el('div', 'vra-meter', el('div', '', el('span', '', label), left), bar), left, bar, fill };
            };
            const daily = meter('Daily loss 5%');
            const overall = meter('Overall loss 10%');
            const flagList = el('ul', 'vra-flags');
            const flags = fold('', flagList);
            const limits = el('div', 'vra-limits', daily.root, overall.root, flags.root);
            limits.title = 'The day resets at 00:00 server time (17:00 New York). Floating losses count.';

            // ── closed trades ──
            const histCap = el('span', 'vra-cap');
            const histList = el('div', 'vra-hist');
            const history = el('div', '', histCap, histList);

            // ── the next session's settings: editable until the session's first order ──
            const balance = createInput({ fill: false, size: 'sm' });
            balance.input.type = 'number';
            balance.input.min = '100';
            balance.input.step = '100';
            balance.input.value = String(settingsOf(host).balance);
            balance.input.setAttribute('aria-label', 'Custom starting balance (USD)');
            /** The custom amount's field is out, in place of a preset. */
            let custom = !BALANCE_PRESETS.includes(settingsOf(host).balance);
            const setBalance = (v: number): void => {
                if (v >= 100) settings.set(host, { ...settingsOf(host), balance: v });
                balance.input.value = String(settingsOf(host).balance);
                ctx.stateChanged();
                sessions.get(host)?.reset();
                render(true);
            };
            balance.input.addEventListener('change', () => setBalance(Number(balance.input.value)));
            const presets = BALANCE_PRESETS.map((v) => {
                const b = el('button', { type: 'button', textContent: `${v / 1000}k` });
                b.addEventListener('click', () => {
                    custom = false;
                    setBalance(v);
                });
                return b;
            });
            const customChip = attrs(el('button', { type: 'button', textContent: 'Custom' }), { 'data-custom': '' });
            customChip.addEventListener('click', () => {
                custom = true;
                render(true);
                balance.input.focus();
                balance.input.select();
            });
            const chips = attrs(el('div', 'vra-chips', ...presets, customChip), { role: 'group', 'aria-label': 'Starting balance (USD)' });
            const customRow = el('div', 'vra-row', el('span', '', 'Amount (USD)'), balance.el);
            const prop = createSwitch({
                defaultChecked: settingsOf(host).prop,
                onCheckedChange: (on) => {
                    settings.set(host, { ...settingsOf(host), prop: on });
                    ctx.stateChanged();
                    sessions.get(host)?.reset();
                    render(true);
                },
            });
            const propRow = el('div', 'vra-row', el('span', '', 'Prop firm rules'), prop.el);
            const setupNote = el('div', 'vra-note');
            const setup = fold('Session settings', el('span', 'vra-cap', 'Starting balance (USD)'), chips, customRow, propRow, setupNote);
            setup.root.classList.add('vra-setup');
            setup.root.open = true;

            // ── each charted symbol's spread: changeable at any time, it prices the bars to come ──
            const spreadRows = el('div', 'vra-rows');
            const spreadInputs = new Map<string, HTMLInputElement>();
            const setSpread = (symbol: string, input: HTMLInputElement): void => {
                const cfg = settingsOf(host);
                const spreads = { ...cfg.spreads };
                const v = Number(input.value);
                if (input.value.trim() === '') delete spreads[symbol];
                else if (Number.isInteger(v) && v >= 0) spreads[symbol] = v;
                settings.set(host, { ...cfg, spreads });
                input.value = spreads[symbol] == null ? '' : String(spreads[symbol]);
                ctx.stateChanged();
                const session = sessions.get(host);
                if (session?.live) {
                    session.feed.specOf(symbol); // the account takes the new spread before the next bar
                    session.feed.changed();
                }
            };
            const spreadNote = el('div', 'vra-note', "Empty follows the terminal's current spread.");
            const spread = fold('Spread (points)', spreadRows, spreadNote);
            let spreadSymbols = '';

            root.append(head, empty, stats, more.root, limits, history, setup.root, spread.root);
            body.append(root);

            /** What the history list and the curve last drew: rebuilt only for another account or another trade. */
            let drawn: { account: PaperAccount; trades: number } | null = null;
            let wasLocked: boolean | null = null;

            /** One spread row per symbol the tab charts, each showing the terminal's spread as its hint. */
            function renderSpreads(): void {
                // A workspace tab hands its panels the workspace context; a single chart has only its own.
                const charts = (ctx as Partial<WorkspaceWidgetContext>).cells?.map((c) => c.chart) ?? [ctx.chart];
                const symbols = [...new Set(charts.map((c) => chartSymbol(c).toUpperCase()).filter(Boolean))];
                if (symbols.join() !== spreadSymbols) {
                    spreadSymbols = symbols.join();
                    spreadInputs.clear();
                    spreadRows.replaceChildren(
                        ...symbols.map((symbol) => {
                            const field = createInput({ fill: false, size: 'sm' });
                            const input = field.input;
                            input.type = 'number';
                            input.min = '0';
                            input.step = '1';
                            input.value = String(settingsOf(host).spreads[symbol] ?? '');
                            input.setAttribute('aria-label', `${symbol} spread in points`);
                            input.addEventListener('change', () => setSpread(symbol, input));
                            spreadInputs.set(symbol, input);
                            return el('div', 'vra-row', el('span', '', symbol), field.el);
                        }),
                    );
                }
                for (const [symbol, input] of spreadInputs) {
                    const s = router.live.specOf(symbol);
                    const hint = s && s.bid > 0 && s.ask >= s.bid ? String(Math.round((s.ask - s.bid) * 10 ** s.digits)) : '';
                    if (input.placeholder !== hint) input.placeholder = hint;
                }
                spread.root.hidden = spreadInputs.size === 0;
            }

            /** Draws account `a`'s closed trades and its equity curve. */
            function renderHistory(a: PaperAccount): void {
                const points = balancePoints(a.startBalance, a.history);
                curve.toggleAttribute('hidden', points.length < 2);
                if (points.length >= 2) {
                    const { points: d, baseY } = curvePoints(points, a.startBalance);
                    line.setAttribute('points', d);
                    attrs(baseLine, { y1: String(baseY), y2: String(baseY) });
                    const last = points[points.length - 1]! - a.startBalance;
                    curve.dataset.tone = last > 0 ? 'gain' : last < 0 ? 'loss' : '';
                }
                histList.replaceChildren(
                    ...[...a.history].reverse().map((t) => {
                        const item = el(
                            'div',
                            'vra-trade',
                            attrs(el('span', 'vra-side', t.side.toUpperCase()), { 'data-side': t.side }),
                            el('span', '', `${t.symbol} ${t.volume}`, el('small', '', `${REASON[t.reason] ?? t.reason} · ${when(t.closeTime)}`)),
                            el('b', tone(t.profit), signed(t.profit)),
                        );
                        item.title = `${t.entry.toFixed(t.digits)} → ${t.exit.toFixed(t.digits)} · ${when(t.closeTime)} UTC`;
                        return item;
                    }),
                );
            }

            /** `force` draws even while the panel is closed (its own controls changed). */
            function render(force = false): void {
                // Closed: the next open draws. Every replayed tick lands here.
                if (!force && body.offsetWidth === 0) return;
                renderSpreads();
                const session = sessions.get(host);
                // Editable until the session's first order; 1,000 USD unless changed.
                const locked = session?.live === true && !untouched(session);
                const startBalance = settingsOf(host).balance;
                for (const [i, b] of presets.entries()) {
                    b.disabled = locked;
                    b.setAttribute('aria-pressed', String(!custom && BALANCE_PRESETS[i] === startBalance));
                }
                customChip.disabled = locked;
                customChip.setAttribute('aria-pressed', String(custom));
                customRow.hidden = !custom;
                balance.input.disabled = locked;
                prop.setDisabled(locked);
                if (locked !== wasLocked) {
                    wasLocked = locked;
                    setup.root.open = !locked; // out of the way once it can no longer change
                }
                put(setupNote, locked ? 'Fixed after the first order. Pick a new start bar to change it.' : session?.live ? 'A change restarts the session until its first order.' : 'Applies to the next replay session.');
                for (const node of [head, stats, more.root, history]) node.hidden = !session;
                empty.hidden = Boolean(session);
                limits.hidden = !session?.account.prop;
                if (!session) return;

                const a = session.account;
                const snap = a.snapshot().account;
                const st = a.stats();
                const p = a.propStatus();
                state.dataset.state = p.terminated ? 'closed' : session.live ? 'live' : '';
                put(state, `${p.terminated ? 'Closed' : session.live ? 'Replay' : 'Ended'}${a.prop ? ' · Prop' : ''}`);
                put(equity, money(snap.equity));
                put(net, `${signed(st.netProfit)} (${((st.netProfit / a.startBalance) * 100).toFixed(2)}%)`, tone(st.netProfit));
                put(open, a.positions.length ? `· Open ${signed(snap.profit)}` : '', tone(snap.profit));
                put(alert, p.terminated ? `Account closed: ${p.terminated}.` : '');
                alert.hidden = !p.terminated;

                put(trades.value, String(st.trades));
                put(trades.note, st.trades ? `${st.wins}W · ${st.losses}L` : '');
                put(winRate.value, st.winRate == null ? '—' : `${st.winRate.toFixed(0)}%`);
                winFill.style.width = `${st.winRate ?? 0}%`;
                put(factor.value, st.profitFactor == null ? (st.wins > 0 ? '∞' : '—') : st.profitFactor.toFixed(2));
                put(drawdown.value, `${st.maxDrawdownPct.toFixed(1)}%`);
                put(drawdown.note, st.maxDrawdown > 0 ? money(st.maxDrawdown) : '');

                put(balanceNow.value, money(snap.balance));
                put(freeMargin.value, money(snap.freeMargin));
                put(expectancy.value, st.expectancy == null ? '—' : signed(st.expectancy), tone(st.expectancy ?? 0));
                put(averages.value, `${st.averageWin == null ? '—' : money(st.averageWin)} / ${st.averageLoss == null ? '—' : money(-st.averageLoss)}`);
                put(leverage.value, `1:${a.leverage}`);

                if (a.prop) {
                    const room = (m: typeof daily, floor: number, span: number): void => {
                        const left = Math.max(0, snap.equity - floor);
                        const used = Math.min(1, Math.max(0, 1 - left / span));
                        put(m.left, `${money(left)} left`);
                        m.root.title = `Floor ${money(floor)}`;
                        m.fill.style.width = `${used * 100}%`;
                        m.bar.dataset.level = level(used);
                    };
                    room(daily, p.dailyFloor, p.dailyFloor / 0.95 - p.dailyFloor);
                    room(overall, p.overallFloor, a.startBalance - p.overallFloor);
                    flags.root.hidden = p.warnings.length === 0;
                    put(flags.summary, `${p.warnings.length} flagged`);
                    if (flagList.childElementCount !== Math.min(8, p.warnings.length)) {
                        flagList.replaceChildren(...p.warnings.slice(-8).reverse().map((w) => el('li', '', `${when(w.time)} · ${w.text}`)));
                    }
                }

                put(histCap, a.history.length ? `History · ${a.history.length}` : 'No closed trades yet');
                if (drawn?.account !== a || drawn.trades !== a.history.length) {
                    drawn = { account: a, trades: a.history.length };
                    renderHistory(a);
                }
            }

            /** A panel left open in a saved workspace comes back closed until the tab's replay opens. */
            const closeIfIdle = (): void => {
                if (!host.hasAttribute(REPLAY_OPEN_ATTR)) queueMicrotask(() => ctx.togglePanel(PANEL_ID, false));
            };
            const draw = (): void => render();
            const offs = [router.on(draw), changes.on(draw)];
            render(true);
            closeIfIdle();
            return {
                onOpen: () => {
                    closeIfIdle();
                    render(true);
                },
                destroy() {
                    for (const off of offs) off();
                    prop.destroy();
                },
            };
        },
    });
}
