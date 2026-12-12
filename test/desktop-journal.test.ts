import { describe, expect, it } from 'vitest';
import { accountTrades, breakdown, dailySummary, emptyJournal, equityCurve, fromLegacy, journalStats, mergeDeals, ruleProgress, type JournalDeal, type LegacyDump } from '../desktop/journal/model';

const NOON = Date.UTC(2026, 10, 26, 12);
const HOUR = 3_600_000;

const deal = (over: Partial<JournalDeal>): JournalDeal => ({
    ticket: 1,
    position: 1,
    time: NOON,
    type: 'buy',
    entry: 'in',
    symbol: 'NAS100',
    volume: 1,
    price: 100,
    sl: 0,
    tp: 0,
    commission: 0,
    swap: 0,
    fee: 0,
    profit: 0,
    ...over,
});

const journalWith = (deals: JournalDeal[]) => {
    const data = emptyJournal();
    data.accounts['1@S'] = { login: 1, server: 'S', currency: 'USD', deals: mergeDeals([], deals) };
    return data;
};

describe('Zentra Journal trades', () => {
    it('builds one trade per position from its deals, with net P&L and R', () => {
        const data = journalWith([
            deal({ ticket: 1, position: 7, type: 'sell', price: 100, sl: 110, commission: -1 }),
            deal({ ticket: 2, position: 7, type: 'buy', entry: 'out', price: 95, profit: 50, time: NOON + HOUR }),
            // Another position on the same symbol stays its own trade.
            deal({ ticket: 3, position: 8, type: 'buy', price: 100, time: NOON + 2 * HOUR }),
            deal({ ticket: 4, position: 8, type: 'sell', entry: 'out', price: 98, profit: -20, swap: -0.5, time: NOON + 3 * HOUR }),
        ]);
        const [later, first] = accountTrades(data, '1@S');
        expect(first).toMatchObject({ key: '1@S#7', direction: 'short', entry: 100, exit: 95, net: 49, sl: 110, r: 0.5 });
        expect(later).toMatchObject({ key: '1@S#8', direction: 'long', net: -20.5, sl: null, r: null });
    });

    it('leaves out a position that is still open, and cash deals', () => {
        const data = journalWith([
            deal({ ticket: 1, position: 7, volume: 2 }),
            deal({ ticket: 2, position: 7, type: 'sell', entry: 'out', volume: 1, profit: 5 }),
            deal({ ticket: 3, position: 0, type: 'balance', entry: 'in', profit: 1000 }),
        ]);
        expect(accountTrades(data, '1@S')).toEqual([]);
    });

    it('lets the stop the trader set win over the opening deal', () => {
        const data = journalWith([deal({ ticket: 1, sl: 90 }), deal({ ticket: 2, type: 'sell', entry: 'out', price: 110, profit: 10 })]);
        data.trades['1@S#1'] = { sl: 95 };
        expect(accountTrades(data, '1@S')[0]).toMatchObject({ sl: 95, r: 2 });
    });

    it('merges a sync into the deals it already has by ticket', () => {
        const merged = mergeDeals([deal({ ticket: 1, profit: 0 }), deal({ ticket: 2, time: NOON + HOUR })], [deal({ ticket: 1, profit: 9 }), deal({ ticket: 3, time: NOON - HOUR })]);
        expect(merged.map((d) => [d.ticket, d.profit])).toEqual([
            [3, 0],
            [1, 9],
            [2, 0],
        ]);
    });
});

describe('Zentra Journal figures', () => {
    const trades = accountTrades(
        journalWith(
            [30, -10, -20, 40].flatMap((profit, i) => [
                deal({ ticket: i * 2 + 1, position: i + 1, time: NOON + i * HOUR }),
                deal({ ticket: i * 2 + 2, position: i + 1, type: 'sell', entry: 'out', profit, time: NOON + i * HOUR + 1 }),
            ]),
        ),
        '1@S',
    );

    it('computes win rate, profit factor, expectancy and drawdown', () => {
        expect(journalStats(trades)).toMatchObject({ trades: 4, wins: 2, losses: 2, winRate: 0.5, net: 40, profitFactor: 70 / 30, avgWin: 35, avgLoss: -15, expectancy: 10, maxDrawdown: 30 });
        expect(journalStats([])).toMatchObject({ trades: 0, winRate: null, profitFactor: null, maxDrawdown: 0 });
    });

    it('counts streaks, days, holding time and trades left to review', () => {
        expect(journalStats(trades)).toMatchObject({ streak: 1, longestWinStreak: 1, longestLossStreak: 2, dayWinRate: 1, avgHoldMs: 1, toReview: 4 });
        expect(journalStats(trades).bestDay).toEqual(journalStats(trades).worstDay);
    });

    it('groups trades by symbol, weekday, holding time and tag', () => {
        const tagged = trades.map((t, i) => ({ ...t, note: { tags: i < 2 ? ['A+', 'London'] : ['London'] } }));
        expect(breakdown(tagged, 'tag')).toEqual([
            { key: 'London', trades: 4, wins: 2, net: 40 },
            { key: 'A+', trades: 2, wins: 1, net: 20 },
        ]);
        expect(breakdown(trades, 'hold')).toEqual([{ key: '< 5 min', trades: 4, wins: 2, net: 40 }]);
        expect(breakdown(trades, 'direction')).toEqual([{ key: 'Long', trades: 4, wins: 2, net: 40 }]);
        expect(breakdown(trades, 'setup')).toEqual([]);
    });

    it('runs the equity curve oldest first and sums each day', () => {
        expect(equityCurve(trades).map((p) => p.y)).toEqual([30, 20, 0, 40]);
        expect([...dailySummary(trades).values()]).toEqual([{ net: 40, trades: 4, wins: 2 }]);
    });

    it('measures a challenge against its limits', () => {
        const rules = { startBalance: 2500, profitTarget: 125, maxLoss: 250, dailyLoss: 125 };
        expect(ruleProgress(rules, trades, NOON)).toEqual({ profit: 40, target: 40 / 125, maxLoss: 0, dailyLoss: 0, todayNet: 40, todayTrades: 4 });
        const losing = trades.filter((t) => t.net < 0);
        expect(ruleProgress(rules, losing, NOON)).toMatchObject({ target: 0, maxLoss: 30 / 250, dailyLoss: 30 / 125 });
    });
});

describe('Zentra Journal import of the earlier journal', () => {
    const dump: LegacyDump = {
        accounts: [
            { id: 'a1', name: 'MT5 26969858 · FivePercentOnline-Real', alias: 'The5er', currency: 'USD' },
            { id: 'a2', name: 'Manual', alias: null, currency: 'USD' },
        ],
        executions: [
            { id: 'x1', account_id: 'a1', symbol: 'NAS100', side: 'sell', quantity: 0.68, price: 26154.42, fee: 0.5, executed_at: '2026-11-26T08:06:50.636Z', import_metadata_json: '{"id":"447265491","group":"mt5:637138320"}' },
            { id: 'x2', account_id: 'a1', symbol: 'NAS100', side: 'buy', quantity: 0.68, price: 26147.39, fee: 0, executed_at: '2026-11-26T08:34:11.127Z', import_metadata_json: '{"id":"447277409","group":"mt5:637138320","reportedGrossPnl":4.78}' },
        ],
        trades: [{ key: 'old', account_id: 'a1', execution_ids_json: '["x1","x2"]', notes: 'Waited for the sweep', tags_json: '["A+"]', stop_loss: 26190.98, profit_target: null }],
        days: [{ date: '2026-12-10', note: '' }],
        settings: [{ key: 'accountRules', value: '{"a1":{"startBalance":2500,"profitTarget":125,"maxLoss":250,"dailyLoss":125,"plan":"High Stakes"}}' }],
        shots: [
            { ownerType: 'day', ownerId: '2026-12-10', name: 'plan|bearish|Daily|image.png', file: 'f1.png' },
            { ownerType: 'trade', ownerId: 'old', name: 'entry.png', file: 'f2.png' },
        ],
    };

    it('keeps MT5 accounts, rebuilds their trades with the same net P&L and moves the notes over', () => {
        const data = fromLegacy(dump);
        expect(Object.keys(data.accounts)).toEqual(['26969858@FivePercentOnline-Real']);
        const account = data.accounts['26969858@FivePercentOnline-Real']!;
        expect(account).toMatchObject({ alias: 'The5er', rules: { startBalance: 2500, profitTarget: 125, maxLoss: 250, dailyLoss: 125 } });
        const [trade] = accountTrades(data, '26969858@FivePercentOnline-Real');
        expect(trade).toMatchObject({ position: 637138320, direction: 'short', sl: 26190.98, note: { notes: 'Waited for the sweep', tags: ['A+'], shots: [{ file: 'f2.png', name: 'entry.png' }] } });
        expect(trade!.net).toBeCloseTo(4.28);
        expect(data.days['2026-12-10']).toEqual({ shots: [{ file: 'f1.png', name: 'image.png' }] });
    });
});
