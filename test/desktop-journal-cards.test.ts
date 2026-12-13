// The journal cards the Telegram bot sends: what each picture shows, read from its SVG.
import { describe, expect, it } from 'vitest';
import { calendarCard, listCard, statsCard, summaryCard, tradeRows } from '../desktop/journal/cards';
import { accountTrades, emptyJournal, mergeDeals, type JournalDeal } from '../desktop/journal/model';

const NOON = new Date(2026, 10, 26, 12).getTime();
const HOUR = 3_600_000;

const deal = (over: Partial<JournalDeal>): JournalDeal => ({ ticket: 1, position: 1, time: NOON, type: 'buy', entry: 'in', symbol: 'NAS100', volume: 1, price: 100, sl: 0, tp: 0, commission: 0, swap: 0, fee: 0, profit: 0, ...over });

const data = emptyJournal();
data.accounts['1@S'] = {
    login: 1,
    server: 'S',
    currency: 'USD',
    deals: mergeDeals([], [
        deal({ ticket: 1, position: 7, type: 'sell', price: 100, sl: 110, commission: -1 }),
        deal({ ticket: 2, position: 7, type: 'buy', entry: 'out', price: 95, profit: 50, time: NOON + HOUR }),
        deal({ ticket: 3, position: 8, type: 'buy', price: 100, time: NOON + 2 * HOUR }),
        deal({ ticket: 4, position: 8, type: 'sell', entry: 'out', price: 98, profit: -20, swap: -0.5, time: NOON + 3 * HOUR }),
    ]),
};
const trades = accountTrades(data, '1@S');

describe('Zentra Journal cards', () => {
    it('shows net P&L with its curve, today, the open positions, balance and equity', () => {
        const { svg, width, height } = summaryCard({ account: 'The5er · 1', currency: 'USD', trades, balance: 5028.5, equity: 5040, floating: 11.5, positions: 1, now: NOON });
        expect([width, height]).toEqual([960, 450]);
        expect(svg).toContain('+28<tspan opacity="0.55">.50</tspan>');
        expect(svg).toContain('2 trades (1W / 1L) · +14.25 per trade');
        expect(svg).toContain('<path d="M');
        expect(svg).toContain('>The5er · 1<');
        expect(svg).toContain('>2 closed<');
        expect(svg).toContain('>5,028.50<');
        expect(svg).toContain('>1 position<');
    });

    it('draws the curve over zero in green and under it in red', () => {
        const dip = emptyJournal();
        dip.accounts['1@S'] = {
            login: 1,
            server: 'S',
            currency: 'USD',
            deals: mergeDeals([], [
                deal({ ticket: 1, position: 8, type: 'buy', price: 100 }),
                deal({ ticket: 2, position: 8, type: 'sell', entry: 'out', price: 98, profit: -20, time: NOON + HOUR }),
                deal({ ticket: 3, position: 7, type: 'buy', price: 100, time: NOON + 2 * HOUR }),
                deal({ ticket: 4, position: 7, type: 'sell', entry: 'out', price: 105, profit: 50, time: NOON + 3 * HOUR }),
            ]),
        };
        const { svg } = summaryCard({ account: 'A', currency: 'USD', trades: accountTrades(dip, '1@S'), balance: 0, equity: 0, floating: 0, positions: 0, now: NOON });
        const strokes = [...svg.matchAll(/<path d="M[^"]*" fill="none" stroke="([^"]+)"[^>]*clip-path/g)].map((m) => m[1]);
        expect(strokes).toEqual(['#089981', '#f23645']);
    });

    it('shows the figures as tiles', () => {
        const { svg } = statsCard('The5er · 1', trades);
        expect(svg).toContain('>50.0%<');
        expect(svg).toContain('>1 wins · 1 losses<');
        expect(svg).toContain('>The5er · 1 · 2 trades<');
    });

    it('lists rows, says when there are none, and escapes what it prints', () => {
        expect(listCard('Open positions', '', [], 'No open positions.').svg).toContain('>No open positions.<');
        const card = listCard('Recent trades', 'A&B', tradeRows(trades), '');
        expect(card.svg).toContain('>A&amp;B<');
        expect(card.svg).toContain('>NAS100 · short<');
        expect(card.svg).toContain('>+49.00<');
        expect(card.svg).toContain('>−20.50<');
        expect(card.height).toBe(92 + 2 * 62 + 50);
    });

    it("draws the month from Monday with each trading day's result", () => {
        const { svg, height } = calendarCard('The5er · 1', '2026-11', trades);
        // 1 November 2026 is a Sunday: six blank days, then 30 days, in six weeks.
        expect(height).toBe(136 + 6 * 86 + 56);
        expect(svg).toContain('November 2026 · +28.50 · 1 trading day');
        expect(svg).toContain('>2 trades<');
    });
});
