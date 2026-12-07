import type { Mt5OrderType, Mt5Provider, Mt5Snapshot } from '../../src/data/providers/mt5';
import { serverDay } from '../replay/paper';
import { readJson, writeJson } from '../lib/storage';
import { money } from '../lib/format';
import { newsNear, symbolCurrencies, type NewsCalendar, type NewsEvent } from './news';

// Account guards: limits the user sets below a prop firm's rules, so the Trade panel refuses an
// order that would break one. They hold on the terminal's account only (a replay has its own rules),
// and only stop new orders: closing, cancelling and moving stops always go through.

export interface GuardSettings {
    /** No new order within `newsMinutes` of high-impact news on the symbol's currencies. */
    news: boolean;
    newsMinutes: number;
    /** No new order once the day's loss, floating included, reaches this share of the day's start. */
    dailyLoss: boolean;
    dailyLossPercent: number;
    /** Every order needs a stop loss, and risks at most `maxRiskPercent` of the balance. */
    stopLoss: boolean;
    maxRiskPercent: number;
    /** No order against a position or pending order on the same symbol (hedges, news brackets). */
    noHedge: boolean;
    /** At most `maxOpenCount` positions and pending orders together. */
    maxOpen: boolean;
    maxOpenCount: number;
    /** At most `ratePerMinute` new orders in any minute. */
    rate: boolean;
    ratePerMinute: number;
}

export const DEFAULT_GUARDS: GuardSettings = {
    news: false, newsMinutes: 2,
    dailyLoss: false, dailyLossPercent: 4,
    stopLoss: false, maxRiskPercent: 1,
    noHedge: false,
    maxOpen: false, maxOpenCount: 3,
    rate: false, ratePerMinute: 5,
};

/** What the guards know when an order is about to go out. */
export interface GuardState {
    snapshot: Mt5Snapshot;
    /** The higher of the balance and equity when the server day began; null until known. */
    dayRef: number | null;
    news: readonly NewsEvent[];
    /** Send times of the latest orders, epoch ms. */
    sent: readonly number[];
    now: number;
}

export interface GuardOrder {
    symbol: string;
    type: Mt5OrderType;
    /** Money lost at the stop; null without one. */
    risk: number | null;
    currencyProfit?: string;
}

const MINUTE = 60_000;
const time = (t: number): string => new Date(t).toLocaleString([], { weekday: 'short', hour: '2-digit', minute: '2-digit' });

/** Why the guards refuse `order`, or '' when it may go out. */
export function guardCheck(g: GuardSettings, order: GuardOrder, s: GuardState): string {
    const { account, positions, orders } = s.snapshot;
    if (g.dailyLoss) {
        if (s.dayRef == null) return 'Daily loss guard: reading the day\'s starting balance…';
        const budget = (s.dayRef * g.dailyLossPercent) / 100;
        const lost = Math.max(0, s.dayRef - account.equity);
        if (lost >= budget) return `Daily loss guard: −${money(lost)} today reached your ${g.dailyLossPercent}% limit (${money(budget)}).`;
        if (order.risk == null) return 'Daily loss guard: set a stop loss so the order\'s risk is known.';
        if (lost + order.risk > budget) return `Daily loss guard: this order risks ${money(order.risk)}, but only ${money(budget - lost)} of today's limit is left.`;
    }
    if (g.stopLoss) {
        if (order.risk == null) return 'Stop loss guard: set a stop loss.';
        const pct = (order.risk / account.balance) * 100;
        if (pct > g.maxRiskPercent + 1e-9) return `Stop loss guard: this order risks ${pct.toFixed(2)}% of the balance, over your ${g.maxRiskPercent}% cap.`;
    }
    if (g.news) {
        const e = newsNear(s.news, symbolCurrencies(order.symbol, order.currencyProfit), s.now, g.newsMinutes);
        if (e) return `News guard: ${e.currency} ${e.title} at ${time(e.time)}. Orders open again at ${time(e.time + g.newsMinutes * MINUTE)}.`;
    }
    if (g.noHedge) {
        const sideOf = (type: string): string => type.split('_')[0] ?? '';
        const mine = sideOf(order.type);
        const same = (symbol: string): boolean => symbol.toUpperCase() === order.symbol.toUpperCase();
        const other = [...positions.filter((p) => same(p.symbol)).map((p) => p.side), ...orders.filter((o) => same(o.symbol)).map((o) => sideOf(o.type))].find((side) => side !== mine);
        if (other) return `Hedge guard: a ${other} position or order is open on ${order.symbol}; an opposite order would hedge it.`;
    }
    if (g.maxOpen && positions.length + orders.length >= g.maxOpenCount) return `Open trades guard: ${positions.length + orders.length} positions and orders are open, your limit is ${g.maxOpenCount}.`;
    if (g.rate) {
        const recent = s.sent.filter((t) => s.now - t < MINUTE);
        if (recent.length >= g.ratePerMinute) return `Order rate guard: ${recent.length} orders in the last minute. Wait ${Math.ceil((recent[0]! + MINUTE - s.now) / 1000)} s.`;
    }
    return '';
}

/** Where the server day that holds `now` began, epoch ms: 00:00 server time, 17:00 in New York. */
export function serverDayStart(now: number): number {
    const [y, m, d] = serverDay(now).split('-').map(Number) as [number, number, number];
    const offset = /GMT([+-]\d+)/.exec(new Intl.DateTimeFormat('en-US', { timeZone: 'America/New_York', timeZoneName: 'shortOffset' }).format(now))?.[1];
    return Date.UTC(y, m - 1, d) - (Number(offset ?? -5) + 7) * 3_600_000;
}

/** A closed deal as the Expert Advisor reports it; only what the day's result needs. */
interface Deal {
    type: string;
    profit: number;
    swap: number;
    commission: number;
    fee: number;
}

/** The trading result of `deals`: profit, swap, commission and fees, deposits and withdrawals left out. */
export function tradingResult(deals: readonly Deal[]): number {
    return deals.reduce((sum, d) => (d.type === 'buy' || d.type === 'sell' ? sum + d.profit + d.swap + d.commission + d.fee : sum), 0);
}

export interface TradeGuard {
    settings(account: string): GuardSettings;
    save(account: string, settings: GuardSettings): void;
    /** Why the live account may not place `order` now, or ''. */
    check(order: GuardOrder): string;
    /** An order went out on the live account. */
    sent(): void;
    /** The day's starting reference of the live account, and whether it is an estimate. */
    day(): { ref: number | null; estimate: boolean };
    readonly calendar: NewsCalendar;
}

const SETTINGS_KEY = 'zentra-trade-guards';
const DAY_KEY = 'zentra-trade-guard-day';
/** Zentra saw the account this close to the day's turn: the first snapshot after it is the day's start. */
const CONTINUOUS_MS = 2 * MINUTE;

const accountKey = (s: Mt5Snapshot | null): string => (s ? `${s.account.login}@${s.account.server}` : '');

function readSettings(account: string): GuardSettings {
    const raw = (readJson(SETTINGS_KEY) as Record<string, Record<string, unknown>> | null)?.[account] ?? {};
    const out = { ...DEFAULT_GUARDS };
    for (const [k, v] of Object.entries(DEFAULT_GUARDS) as Array<[keyof GuardSettings, unknown]>) {
        const got = raw[k];
        if (typeof got === typeof v && (typeof got !== 'number' || (Number.isFinite(got) && got > 0))) (out as Record<string, unknown>)[k] = got;
    }
    return out;
}

/**
 * The live account's guards. The day's starting reference is the higher of the balance and equity
 * at the server day's turn when Zentra was running then, and otherwise the balance before today's
 * closed trades, read from the terminal's deals.
 */
export function createTradeGuard(feed: { snapshot: Mt5Snapshot | null; on(cb: (s: Mt5Snapshot | null) => void): () => void }, provider: Pick<Mt5Provider, 'call'>, calendar: NewsCalendar): TradeGuard {
    const days = (readJson(DAY_KEY) as Record<string, { day: string; ref: number; estimate?: boolean; seen: number }> | null) ?? {};
    let reading = '';
    let written = 0;
    const sent: number[] = [];

    const track = (snap: Mt5Snapshot | null): void => {
        const key = accountKey(snap);
        if (!snap || !key) return;
        const now = Date.now();
        const today = serverDay(now);
        const rec = days[key];
        if (rec?.day === today) {
            rec.seen = now;
            if (now - written > 30_000) {
                written = now;
                writeJson(DAY_KEY, days);
            }
            return;
        }
        const start = serverDayStart(now);
        const { balance, equity } = snap.account;
        if (rec && rec.seen >= start - CONTINUOUS_MS) {
            days[key] = { day: today, ref: Math.max(balance, equity), seen: now };
            writeJson(DAY_KEY, days);
            return;
        }
        if (reading === key) return;
        reading = key;
        void (async () => {
            const deals: Deal[] = [];
            for (let offset = 0; ; ) {
                const page = await provider.call<{ total: number; deals: Deal[] }>('deals', { from: start, offset });
                deals.push(...page.deals);
                offset += page.deals.length;
                if (!page.deals.length || offset >= page.total) break;
            }
            return { ref: balance - tradingResult(deals), estimate: false };
        })()
            // Without the deals, today's start is unknown: start from now, an estimate that misses earlier losses.
            .catch(() => ({ ref: Math.max(balance, equity), estimate: true }))
            .then(({ ref, estimate }) => {
                if (accountKey(feed.snapshot) === key) {
                    days[key] = { day: today, ref, estimate, seen: Date.now() };
                    writeJson(DAY_KEY, days);
                }
            })
            .finally(() => {
                reading = '';
            });
    };
    feed.on(track);

    const guard: TradeGuard = {
        calendar,
        settings: readSettings,
        save(account, settings) {
            const all = (readJson(SETTINGS_KEY) as Record<string, GuardSettings> | null) ?? {};
            all[account] = settings;
            writeJson(SETTINGS_KEY, all);
            if (settings.news) calendar.start();
        },
        check(order) {
            const snap = feed.snapshot;
            if (!snap) return '';
            const g = readSettings(accountKey(snap));
            if (g.news) calendar.start();
            return guardCheck(g, order, { snapshot: snap, dayRef: guard.day().ref, news: calendar.events(), sent, now: Date.now() });
        },
        sent() {
            sent.push(Date.now());
            while (sent.length > 100) sent.shift();
        },
        day() {
            const rec = days[accountKey(feed.snapshot)];
            return rec?.day === serverDay(Date.now()) ? { ref: rec.ref, estimate: Boolean(rec.estimate) } : { ref: null, estimate: false };
        },
    };
    return guard;
}
