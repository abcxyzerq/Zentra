import { registerIcon, registerSidePanel, registerStatePersistence } from '../../src/plugin';
import type { WorkspaceWidgetContext } from '../../src/workspace';
import type { Vela } from '../../src/Vela';
import type { OHLCV } from '../../src/core/model/ohlcv';
import { createInput } from '@luxalgo/vela-ui/input';
import { createSwitch } from '@luxalgo/vela-ui/switch';
import { timeframeToMs } from '../../src/data/timeframe';
import { PaperAccount } from './paper';
import { createPaperFeed, type TradeRouter } from '../trading/trade-route';
import { chartSymbol } from '../trading/trade-feed';
import { injectStyles } from '../../src/ui';
import { money } from '../lib/format';
import { el } from '../lib/dom';
import { createEmitter } from '../lib/emitter';

// The replay's demo account: each replay session in a tab trades on a fresh account, at the
// starting balance set before the session began, optionally under prop firm rules. The
// Account panel shows the session's balance, results and order history.

export const ACCOUNT_STATE_KEY = 'desktop.replay-account';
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
.vra { display:flex; flex-direction:column; gap:10px; padding:12px; box-sizing:border-box; font:12px/1.4 var(--vela-font, sans-serif); color:var(--vela-fg); font-variant-numeric:tabular-nums; }
.vra [hidden] { display:none; }
.vra-cap { font-size:10px; letter-spacing:.04em; text-transform:uppercase; color:var(--vela-fg-muted); }
.vra-head { display:flex; flex-direction:column; gap:2px; }
.vra-top { display:flex; align-items:center; gap:4px; min-height:18px; }
.vra-top > .vra-cap { margin-right:auto; }
.vra-badge { padding:1px 5px; border-radius:var(--vela-radius-sm, 4px); background:var(--vela-active); color:var(--vela-fg-bright); font-size:10px; font-weight:600; letter-spacing:.05em; text-transform:uppercase; }
.vra-badge[data-state=live] { background:color-mix(in srgb, var(--vela-accent) 20%, transparent); color:var(--vela-accent); }
.vra-badge[data-state=closed] { background:color-mix(in srgb, var(--vela-danger) 20%, transparent); color:var(--vela-danger); }
.vra-equity { font-family:var(--vd-mono, inherit); font-size:20px; font-weight:600; line-height:1.2; color:var(--vela-fg-bright); }
.vra-sub { display:flex; flex-wrap:wrap; gap:0 10px; font-family:var(--vd-mono, inherit); color:var(--vela-fg-muted); }
.vra .vra-gain { color:var(--vela-up); }
.vra .vra-loss { color:var(--vela-down); }
.vra-alert { color:var(--vela-danger); font-size:11.5px; }
.vra-empty { margin:0; color:var(--vela-fg-muted); }
.vra-stats { display:grid; grid-template-columns:repeat(4, 1fr); gap:1px; overflow:hidden; border:1px solid var(--vela-border); border-radius:var(--vela-radius-md, 6px); background:var(--vela-border); }
.vra-stats > div { display:flex; flex-direction:column; gap:1px; min-width:0; padding:6px 8px; background:var(--vela-surface-elev); }
.vra-stats b { font-family:var(--vd-mono, inherit); font-size:12px; font-weight:600; line-height:1.3; color:var(--vela-fg-bright); white-space:nowrap; }
.vra details > summary { display:flex; align-items:center; gap:6px; padding:2px 0; border-radius:var(--vela-radius-sm, 4px); color:var(--vela-fg-muted); list-style:none; cursor:pointer; user-select:none; transition:color .12s; }
.vra details > summary::-webkit-details-marker { display:none; }
.vra details > summary::before { content:''; width:5px; height:5px; margin:0 2px; border-right:1.5px solid currentColor; border-bottom:1.5px solid currentColor; rotate:-45deg; transition:rotate .15s; }
.vra details[open] > summary::before { rotate:45deg; }
.vra details > summary:hover { color:var(--vela-fg-bright); }
.vra details > summary:focus-visible { outline:none; box-shadow:0 0 0 2px var(--vela-focus); }
.vra-rows { display:flex; flex-direction:column; padding-top:2px; }
.vra-row { display:flex; align-items:center; justify-content:space-between; gap:8px; min-height:26px; }
.vra-row > span:first-child { color:var(--vela-fg-muted); }
.vra-row > b { font-family:var(--vd-mono, inherit); font-size:12px; font-weight:500; line-height:1.3; color:var(--vela-fg-bright); }
.vra-note { color:var(--vela-fg-muted); font-size:11px; }
.vra-limits { display:flex; flex-direction:column; gap:8px; }
.vra-meter > div:first-child { display:flex; justify-content:space-between; gap:8px; }
.vra-meter > div:first-child > span { color:var(--vela-fg-muted); }
.vra-meter > div:first-child > b { font-family:var(--vd-mono, inherit); font-size:12px; font-weight:500; line-height:1.3; color:var(--vela-fg-bright); }
.vra-bar { height:4px; margin-top:4px; border-radius:2px; background:var(--vela-surface-sunken, rgb(0 0 0 / .08)); overflow:hidden; }
.vra-bar > i { display:block; height:100%; border-radius:2px; background:var(--vela-danger); transition:width .2s ease-out; }
.vra-flags { margin:4px 0 0; padding:0 0 0 14px; }
.vra-flags li + li { margin-top:3px; }
.vra-hist { display:flex; flex-direction:column; gap:4px; max-height:280px; margin-top:6px; overflow:auto; }
.vra-trade { display:grid; grid-template-columns:1fr auto; gap:0 8px; padding:5px 8px; border:1px solid var(--vela-border); border-radius:var(--vela-radius-md, 6px); background:var(--vela-surface-elev); }
.vra-trade > span { color:var(--vela-fg-bright); font-weight:600; }
.vra-trade > b { font-family:var(--vd-mono, inherit); font-size:12px; font-weight:600; line-height:1.4; }
.vra-trade > small { grid-column:1 / -1; color:var(--vela-fg-muted); font-size:11px; white-space:nowrap; overflow:hidden; text-overflow:ellipsis; }
@media (prefers-reduced-motion: reduce) { .vra *, .vra *::before { transition:none !important; } }
`;

const signed = (v: number): string => `${v > 0 ? '+' : v < 0 ? '−' : ''}${money(Math.abs(v))}`;
const tone = (v: number): string => (v > 0 ? 'vra-gain' : v < 0 ? 'vra-loss' : '');
const when = (t: number): string => new Intl.DateTimeFormat(undefined, { timeZone: 'UTC', month: 'short', day: 'numeric', hour: '2-digit', minute: '2-digit', hourCycle: 'h23' }).format(t);
const REASON: Record<string, string> = { close: 'Closed', sl: 'SL', tp: 'TP', limit: 'Loss limit' };

/** Write `text` (and a class) only when it changed: the panel updates on every replayed tick. */
function put(node: HTMLElement, text: string, className?: string): void {
    if (node.textContent !== text) node.textContent = text;
    if (className !== undefined && node.className !== className) node.className = className;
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
    registerIcon('desktop-account', '<svg viewBox="0 0 16 16" width="1em" height="1em" fill="none" stroke="currentColor" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round"><rect x="2" y="3" width="12" height="10" rx="2"/><path d="M2 6.5h12M5 10h2.5"/></svg>');
    registerSidePanel({
        id: 'desktop.account',
        title: 'Account',
        icon: 'desktop-account',
        width: 300,
        resizable: true,
        minWidth: 260,
        mount(ctx, body) {
            injectStyles('vela-account-style', STYLE);
            const host = ctx.host;
            const root = el('div', 'vra');

            // ── the account at a glance: equity, the session's result, its state ──
            const state = el('span', 'vra-badge');
            const propBadge = el('span', 'vra-badge', 'Prop');
            const equity = el('b', 'vra-equity');
            const net = el('span');
            const open = el('span');
            const top = el('div', 'vra-top');
            top.append(el('span', 'vra-cap', 'Equity'), propBadge, state);
            const sub = el('div', 'vra-sub');
            sub.append(net, open);
            const alert = el('div', 'vra-alert');
            const head = el('div', 'vra-head');
            head.append(top, equity, sub, alert);
            const empty = el('p', 'vra-empty', 'Start a bar replay to trade on the demo account.');

            const cell = (label: string): { root: HTMLElement; value: HTMLElement } => {
                const value = el('b');
                const box = el('div');
                box.append(el('span', 'vra-cap', label), value);
                return { root: box, value };
            };
            const trades = cell('Trades');
            const winRate = cell('Win');
            const factor = cell('PF');
            const drawdown = cell('Max DD');
            const stats = el('div', 'vra-stats');
            stats.append(trades.root, winRate.root, factor.root, drawdown.root);

            const line = (label: string): { root: HTMLElement; value: HTMLElement } => {
                const value = el('b');
                const row = el('div', 'vra-row');
                row.append(el('span', '', label), value);
                return { root: row, value };
            };
            const fold = (title: string, ...children: HTMLElement[]): { root: HTMLDetailsElement; summary: HTMLElement } => {
                const details = el('details');
                const summary = el('summary', '', title);
                const rows = el('div', 'vra-rows');
                rows.append(...children);
                details.append(summary, rows);
                return { root: details, summary };
            };

            // ── the rest of the numbers, a click away ──
            const balanceNow = line('Balance');
            const freeMargin = line('Free margin');
            const expectancy = line('Expectancy');
            const averages = line('Avg win / loss');
            const leverage = line('Leverage');
            const more = fold('More', balanceNow.root, freeMargin.root, expectancy.root, averages.root, leverage.root);

            // ── prop firm limits ──
            const meter = (label: string): { root: HTMLElement; left: HTMLElement; fill: HTMLElement } => {
                const left = el('b');
                const fill = el('i');
                const headRow = el('div');
                headRow.append(el('span', '', label), left);
                const bar = el('div', 'vra-bar');
                bar.append(fill);
                const box = el('div', 'vra-meter');
                box.append(headRow, bar);
                return { root: box, left, fill };
            };
            const daily = meter('Daily loss 5%');
            const overall = meter('Overall loss 10%');
            const flagList = el('ul', 'vra-flags');
            const flags = fold('', flagList);
            const limits = el('div', 'vra-limits');
            limits.title = 'The day resets at 00:00 server time (17:00 New York). Floating losses count.';
            limits.append(daily.root, overall.root, flags.root);

            // ── closed trades ──
            const histCap = el('span', 'vra-cap');
            const histList = el('div', 'vra-hist');
            const history = el('div');
            history.append(histCap, histList);

            // ── the next session's settings: editable until the session's first order ──
            const balance = createInput({ fill: false, size: 'sm' });
            balance.input.type = 'number';
            balance.input.min = '100';
            balance.input.step = '100';
            balance.input.value = String(settingsOf(host).balance);
            balance.input.setAttribute('aria-label', 'Starting balance (USD)');
            balance.input.addEventListener('change', () => {
                const v = Number(balance.input.value);
                if (v >= 100) settings.set(host, { ...settingsOf(host), balance: v });
                balance.input.value = String(settingsOf(host).balance);
                ctx.stateChanged();
                sessions.get(host)?.reset();
                render(true);
            });
            const prop = createSwitch({
                defaultChecked: settingsOf(host).prop,
                onCheckedChange: (on) => {
                    settings.set(host, { ...settingsOf(host), prop: on });
                    ctx.stateChanged();
                    sessions.get(host)?.reset();
                    render(true);
                },
            });
            const balanceRow = el('div', 'vra-row');
            balanceRow.append(el('span', '', 'Starting balance (USD)'), balance.el);
            const propRow = el('div', 'vra-row');
            propRow.append(el('span', '', 'Prop firm rules'), prop.el);
            const setupNote = el('div', 'vra-note');
            const setup = fold('Session settings', balanceRow, propRow, setupNote);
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

            /** What the history list last drew: rebuilt only for another account or another trade. */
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
                            const row = el('div', 'vra-row');
                            row.append(el('span', '', symbol), field.el);
                            return row;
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

            /** `force` draws even while the panel is closed (its own controls changed). */
            function render(force = false): void {
                // Closed: the next open draws. Every replayed tick lands here.
                if (!force && body.offsetWidth === 0) return;
                renderSpreads();
                const session = sessions.get(host);
                // Editable until the session's first order; 1,000 USD unless changed.
                const locked = session?.live === true && !untouched(session);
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
                put(state, p.terminated ? 'Closed' : session.live ? 'Replay' : 'Ended');
                propBadge.hidden = !a.prop;
                put(equity, money(snap.equity));
                put(net, `${signed(st.netProfit)} (${((st.netProfit / a.startBalance) * 100).toFixed(2)}%)`, tone(st.netProfit));
                put(open, a.positions.length ? `Open ${signed(snap.profit)}` : '');
                put(alert, p.terminated ? `Account closed: ${p.terminated}.` : '');
                alert.hidden = !p.terminated;

                put(trades.value, String(st.trades));
                trades.root.title = `${st.wins} won, ${st.losses} lost`;
                put(winRate.value, st.winRate == null ? '—' : `${st.winRate.toFixed(0)}%`);
                put(factor.value, st.profitFactor == null ? (st.wins > 0 ? '∞' : '—') : st.profitFactor.toFixed(2));
                put(drawdown.value, `${st.maxDrawdownPct.toFixed(1)}%`);
                drawdown.root.title = `${money(st.maxDrawdown)} USD`;

                put(balanceNow.value, money(snap.balance));
                put(freeMargin.value, money(snap.freeMargin));
                put(expectancy.value, st.expectancy == null ? '—' : signed(st.expectancy), tone(st.expectancy ?? 0));
                put(averages.value, `${st.averageWin == null ? '—' : money(st.averageWin)} / ${st.averageLoss == null ? '—' : money(-st.averageLoss)}`);
                put(leverage.value, `1:${a.leverage}`);

                if (a.prop) {
                    const room = (m: typeof daily, floor: number, span: number): void => {
                        const left = Math.max(0, snap.equity - floor);
                        put(m.left, `${money(left)} left`);
                        m.root.title = `Floor ${money(floor)}`;
                        m.fill.style.width = `${Math.min(100, Math.max(0, (1 - left / span) * 100))}%`;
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
                    histList.replaceChildren(
                        ...[...a.history].reverse().map((t) => {
                            const row = el('div', 'vra-trade');
                            const detail = `${t.entry.toFixed(t.digits)} → ${t.exit.toFixed(t.digits)} · ${REASON[t.reason] ?? t.reason} · ${when(t.closeTime)}`;
                            const small = el('small', '', detail);
                            small.title = `${detail} UTC`;
                            row.append(el('span', '', `${t.symbol} ${t.side} ${t.volume}`), el('b', tone(t.profit), signed(t.profit)), small);
                            return row;
                        }),
                    );
                }
            }

            const draw = (): void => render();
            const offs = [router.on(draw), changes.on(draw)];
            render(true);
            return {
                onOpen: () => render(true),
                destroy() {
                    for (const off of offs) off();
                    prop.destroy();
                },
            };
        },
    });
}
