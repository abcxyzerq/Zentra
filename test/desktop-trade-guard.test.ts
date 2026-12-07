// @vitest-environment jsdom
import { afterEach, describe, expect, it, vi } from 'vitest';
import type { Mt5Snapshot } from '../src/data/providers/mt5';
import { createTradeGuard, DEFAULT_GUARDS, guardCheck, serverDayStart, tradingResult, type GuardSettings, type GuardState } from '../desktop/trading/guard';
import { newsNear, parseCalendar, symbolCurrencies, type NewsCalendar } from '../desktop/trading/news';
import { serverDay } from '../desktop/replay/paper';

const NOW = Date.UTC(2026, 11, 2, 13, 30); // Wednesday 13:30 UTC, 08:30 in New York

const snapshot = (over: Partial<Mt5Snapshot['account']> = {}, extra: Partial<Mt5Snapshot> = {}): Mt5Snapshot => ({
    account: { login: 7, server: 'Firm-Demo', currency: 'USD', mode: 'demo', balance: 10_000, equity: 10_000, margin: 0, freeMargin: 10_000, profit: 0, leverage: 100, tradeAllowed: true, tradeBlocked: '', ...over },
    positions: [],
    orders: [],
    ...extra,
});
const position = (symbol: string, side: 'buy' | 'sell') => ({ ticket: 1, symbol, digits: 5, side, volume: 1, price: 1.1, current: 1.1, sl: 0, tp: 0, profit: 0, swap: 0, time: 0, magic: 0, comment: '' });
const state = (over: Partial<GuardState> = {}): GuardState => ({ snapshot: snapshot(), dayRef: 10_000, news: [], sent: [], now: NOW, ...over });
const only = (over: Partial<GuardSettings>): GuardSettings => ({ ...DEFAULT_GUARDS, ...over });
const buy = { symbol: 'EURUSD', type: 'buy' as const, risk: 50, currencyProfit: 'USD' };

describe('account guards', () => {
    it('let every order through while all are off', () => {
        expect(guardCheck(DEFAULT_GUARDS, { ...buy, risk: null }, state({ dayRef: null, snapshot: snapshot({ equity: 1 }) }))).toBe('');
    });

    it('stop new orders once the day\'s loss, floating included, reaches the limit', () => {
        const g = only({ dailyLoss: true, dailyLossPercent: 4 });
        expect(guardCheck(g, buy, state({ snapshot: snapshot({ equity: 9_700 }) }))).toBe('');
        expect(guardCheck(g, buy, state({ snapshot: snapshot({ equity: 9_600 }) }))).toMatch(/Daily loss guard: −400\.00/);
    });

    it('refuse an order whose stop would take the day past the limit', () => {
        const g = only({ dailyLoss: true, dailyLossPercent: 4 });
        expect(guardCheck(g, { ...buy, risk: 150 }, state({ snapshot: snapshot({ equity: 9_700 }) }))).toMatch(/only 100\.00 of today's limit is left/);
        expect(guardCheck(g, { ...buy, risk: null }, state())).toMatch(/set a stop loss/);
        expect(guardCheck(g, buy, state({ dayRef: null }))).toMatch(/reading/);
    });

    it('require a stop loss and cap the risk of one trade', () => {
        const g = only({ stopLoss: true, maxRiskPercent: 1 });
        expect(guardCheck(g, { ...buy, risk: null }, state())).toMatch(/set a stop loss/);
        expect(guardCheck(g, { ...buy, risk: 100 }, state())).toBe('');
        expect(guardCheck(g, { ...buy, risk: 101 }, state())).toMatch(/1\.01% of the balance/);
    });

    it('hold orders back around high-impact news on the symbol\'s currencies only', () => {
        const g = only({ news: true, newsMinutes: 2 });
        const news = [{ time: NOW + 90_000, currency: 'USD', title: 'Non-Farm Employment Change' }];
        expect(guardCheck(g, buy, state({ news }))).toMatch(/News guard: USD Non-Farm/);
        expect(guardCheck(g, { ...buy, symbol: 'EURJPY', currencyProfit: 'JPY' }, state({ news }))).toBe('');
        expect(guardCheck(g, buy, state({ news, now: NOW + 90_000 + 121_000 }))).toBe('');
    });

    it('refuse an order against an open trade on the same symbol', () => {
        const g = only({ noHedge: true });
        const held = state({ snapshot: snapshot({}, { positions: [position('EURUSD', 'sell')] }) });
        expect(guardCheck(g, buy, held)).toMatch(/Hedge guard: a sell/);
        expect(guardCheck(g, { ...buy, type: 'sell' }, held)).toBe('');
        expect(guardCheck(g, { ...buy, symbol: 'GBPUSD' }, held)).toBe('');
        // A sell stop waiting makes a buy stop a news bracket.
        const bracket = state({ snapshot: snapshot({}, { orders: [{ ticket: 2, symbol: 'EURUSD', digits: 5, type: 'sell_stop', volume: 1, price: 1.09, sl: 0, tp: 0, time: 0, magic: 0, comment: '' }] }) });
        expect(guardCheck(g, { ...buy, type: 'buy_stop' }, bracket)).toMatch(/Hedge guard/);
    });

    it('cap open trades and orders a minute', () => {
        expect(guardCheck(only({ maxOpen: true, maxOpenCount: 1 }), buy, state({ snapshot: snapshot({}, { positions: [position('GBPUSD', 'buy')] }) }))).toMatch(/Open trades guard/);
        const g = only({ rate: true, ratePerMinute: 2 });
        expect(guardCheck(g, buy, state({ sent: [NOW - 70_000, NOW - 10_000] }))).toBe('');
        expect(guardCheck(g, buy, state({ sent: [NOW - 30_000, NOW - 10_000] }))).toMatch(/Wait 30 s/);
    });
});

describe('the news calendar', () => {
    it('keeps the high-impact events of the feed', () => {
        const events = parseCalendar([
            { title: 'CPI m/m', country: 'USD', date: '2026-12-02T08:30:00-05:00', impact: 'High' },
            { title: 'Retail Sales', country: 'JPY', date: '2026-12-02T18:50:00-05:00', impact: 'Low' },
            { title: 'broken', country: 'EUR', date: 'soon', impact: 'High' },
        ]);
        expect(events).toEqual([{ time: NOW, currency: 'USD', title: 'CPI m/m' }]);
        expect(parseCalendar({ error: 'rate limited' })).toEqual([]);
    });

    it('finds the currencies a symbol moves with', () => {
        expect(symbolCurrencies('EURUSD.r', 'USD').sort()).toEqual(['EUR', 'USD']);
        expect(symbolCurrencies('XAUUSD', 'USD')).toEqual(['USD']);
        expect(symbolCurrencies('GER40', 'EUR')).toEqual(['EUR']);
        expect(newsNear([{ time: NOW, currency: 'ALL', title: 'OPEC' }], ['JPY'], NOW, 1)?.title).toBe('OPEC');
    });
});

describe('the day\'s starting reference', () => {
    afterEach(() => {
        vi.useRealTimers();
        localStorage.clear();
    });

    it('begins the server day at 17:00 in New York', () => {
        expect(serverDayStart(NOW)).toBe(Date.UTC(2026, 11, 1, 22)); // EST, UTC-5
        expect(serverDayStart(Date.UTC(2026, 6, 1, 12))).toBe(Date.UTC(2026, 5, 30, 21)); // EDT, UTC-4
        expect(serverDay(serverDayStart(NOW))).toBe(serverDay(NOW));
        expect(serverDay(serverDayStart(NOW) - 1)).not.toBe(serverDay(NOW));
    });

    it('counts trades only, not deposits', () => {
        expect(tradingResult([
            { type: 'sell', profit: -120, swap: -2, commission: -7, fee: 0 },
            { type: 'balance', profit: 5_000, swap: 0, commission: 0, fee: 0 },
        ])).toBe(-129);
    });

    it('rebuilds today\'s start from the day\'s deals when Zentra starts mid-day', async () => {
        vi.useFakeTimers({ now: NOW, toFake: ['Date'] });
        let listener: ((s: Mt5Snapshot | null) => void) | null = null;
        const feed = { snapshot: snapshot({ balance: 9_800, equity: 9_750 }) as Mt5Snapshot | null, on: (cb: (s: Mt5Snapshot | null) => void) => ((listener = cb), () => {}) };
        const call = vi.fn().mockResolvedValue({ total: 1, deals: [{ type: 'buy', profit: -200, swap: 0, commission: 0, fee: 0 }] });
        const calendar: NewsCalendar = { events: () => [], error: '', start: () => {} };
        const guard = createTradeGuard(feed, { call } as never, calendar);
        expect(guard.day().ref).toBeNull();
        listener!(feed.snapshot);
        await vi.waitFor(() => expect(guard.day().ref).toBe(10_000));
        expect(call).toHaveBeenCalledWith('deals', { from: serverDayStart(NOW), offset: 0 });
        guard.save('7@Firm-Demo', only({ dailyLoss: true, dailyLossPercent: 2 }));
        // 10,000 − 9,750 = 250 lost; 2% leaves −50 of room: nothing more may go out.
        expect(guard.check(buy)).toMatch(/Daily loss guard: −250\.00/);
    });
});
