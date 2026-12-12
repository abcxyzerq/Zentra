// What Zentra's Telegram bot reads in a command, and what it answers from an account snapshot.
import { describe, expect, it } from 'vitest';
import type { Mt5Snapshot } from '../src/data/providers/mt5';
import { accountText, alertRows, calendarMonth, defaultPresetCommand, findPreset, parseChartArgs, parseChartTimeframe, parseCommand, positionRows } from '../desktop/trading/telegram-bot';

const presets = [
    { name: 'ICT Scalp', state: {} },
    { name: 'Swing', state: {} },
];

const snap = (positions: Partial<Mt5Snapshot['positions'][number]>[] = []): Mt5Snapshot =>
    ({
        account: { login: 42, server: 'Demo-Server', currency: 'USD', mode: 'demo', balance: 100_000, equity: 100_050.5 },
        positions: positions.map((p) => ({ symbol: 'EURUSD', digits: 5, side: 'buy', volume: 0.5, price: 1.0841, sl: 0, tp: 0, profit: 0, swap: 0, ...p })),
        orders: [],
    }) as unknown as Mt5Snapshot;

describe('telegram bot', () => {
    it('reads a command, its bot suffix and its argument', () => {
        expect(parseCommand('/chart eurusd')).toEqual({ name: 'chart', args: ['eurusd'] });
        expect(parseCommand('  /chart  eurusd 15m  ICT Scalp ')).toEqual({ name: 'chart', args: ['eurusd', '15m', 'ICT', 'Scalp'] });
        expect(parseCommand('/Summary@ZentraNoti_bot')).toEqual({ name: 'summary', args: [] });
        expect(parseCommand('hello')).toBeNull();
    });

    it("reads /chart's symbol, timeframe and preset, a preset's name with spaces", () => {
        expect(parseChartArgs([])).toEqual({ symbol: '', timeframe: null, preset: '' });
        expect(parseChartArgs(['ustecc'])).toEqual({ symbol: 'USTECC', timeframe: null, preset: '' });
        expect(parseChartArgs(['eurusd', 'H1', 'ICT', 'Scalp'])).toEqual({ symbol: 'EURUSD', timeframe: '60', preset: 'ICT Scalp' });
        // No timeframe: the second word starts the preset's name.
        expect(parseChartArgs(['eurusd', 'Swing'])).toEqual({ symbol: 'EURUSD', timeframe: null, preset: 'Swing' });
        expect(findPreset(presets, 'ict scalp')?.name).toBe('ICT Scalp');
        expect(findPreset(presets, 'Scalp')).toBeUndefined();
    });

    it('sets, shows and clears the preset /chart draws with', () => {
        expect(defaultPresetCommand(['set', 'swing'], presets, '')).toEqual({ text: '/chart now draws with the "Swing" preset unless you name another.', next: 'Swing' });
        expect(defaultPresetCommand(['set', 'Nope'], presets, 'Swing')).toEqual({ text: 'No preset is named "Nope". Presets: ICT Scalp, Swing.' });
        expect(defaultPresetCommand(['clear'], presets, 'Swing').next).toBe('');
        const shown = defaultPresetCommand([], [], 'Swing');
        expect(shown.next).toBeUndefined();
        expect(shown.text).toContain('/chart draws with the "Swing" preset');
        expect(shown.text).toContain('No presets are saved in Zentra yet');
    });

    it('lists open positions with their stops and results', () => {
        expect(positionRows(snap())).toEqual([]);
        expect(positionRows(snap([{ sl: 1.08, tp: 0, profit: -12.5, swap: -0.5 }]))).toEqual([{ main: 'EURUSD · buy 0.5', sub: '@ 1.08410 · SL 1.08000', value: -13 }]);
    });

    it('reads the month /calendar shows', () => {
        const dec = new Date(2026, 11, 12).getTime();
        expect(calendarMonth(undefined, dec)).toBe('2026-12');
        expect(calendarMonth('2026-3', dec)).toBe('2026-03');
        expect(['2026-13', 'March', '26-03'].map((a) => calendarMonth(a, dec))).toEqual([null, null, null]);
    });

    it("reads /chart's timeframe in the terminal's names and the chart's", () => {
        expect(['M15', 'm5', 'H1', 'H4', 'D1', 'W1', 'MN1'].map(parseChartTimeframe)).toEqual(['15', '5', '60', '240', '1440', '10080', '43200']);
        expect(['15m', '15', '4h', '1D', 'D', '1M', '30s'].map(parseChartTimeframe)).toEqual(['15', '15', '240', '1440', '1440', '43200', '30S']);
        expect(['abc', 'H', '0'].map(parseChartTimeframe)).toEqual([null, '60', null]);
    });

    it('names the account and what it holds', () => {
        expect(accountText(snap().account)).toBe('Account 42 · Demo-Server (demo)\nBalance 100,000.00 USD · Equity 100,050.50 USD');
    });

    it('groups alerts by symbol', () => {
        expect(alertRows([])).toEqual([]);
        expect(alertRows([{ symbol: 'EURUSD', price: 1.08 }, { symbol: 'XAUUSD', price: 2400 }, { symbol: 'EURUSD', price: 1.09 }])).toEqual([
            { main: 'EURUSD', sub: '1.08 · 1.09' },
            { main: 'XAUUSD', sub: '2400' },
        ]);
    });
});
