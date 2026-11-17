import { describe, expect, it } from 'vitest';
import { venueLabel } from '../src/widget/statusline-model';
import { oneVenue } from '../src/widget/symbol-picker';

describe('venue labels', () => {
    it('drops a legend chip that only repeats the one provider', () => {
        expect(venueLabel('mt5', [{ name: 'mt5' }])).toBe('');
        expect(venueLabel('MT5', [{ name: 'mt5' }])).toBe('');
    });

    it('keeps a listing venue, and any venue once providers can differ', () => {
        expect(venueLabel('NASDAQ', [{ name: 'equities' }])).toBe('NASDAQ');
        expect(venueLabel('binance', [{ name: 'binance' }, { name: 'coinbase' }])).toBe('binance');
    });

    it('tells a picker whose rows would all carry one badge', () => {
        expect(oneVenue([{ ticker: 'EURUSD', provider: 'mt5' }, { ticker: 'XAUUSD', provider: 'mt5' }])).toBe(true);
        expect(oneVenue([{ ticker: 'AAPL', provider: 'eq', prefix: 'NASDAQ' }, { ticker: 'IBM', provider: 'eq', prefix: 'NYSE' }])).toBe(false);
        expect(oneVenue([])).toBe(true);
    });
});
