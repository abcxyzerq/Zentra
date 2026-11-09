// The shared base-asset heuristic behind the shells' initials badges.
import { describe, it, expect } from 'vitest';
import { baseOf } from '../src/data/symbol-base';

describe('baseOf', () => {
    it('prefers the description first segment, strips Perpetual, falls back to de-suffixed ticker', () => {
        expect(baseOf({ ticker: 'BTCUSDT', description: 'BTC / USDT' })).toBe('BTC');
        expect(baseOf({ ticker: 'BTCUSDT.P', description: 'BTC / USDT Perpetual' })).toBe('BTC');
        expect(baseOf({ ticker: 'ETHUSDT' })).toBe('ETH');
        expect(baseOf({ ticker: 'SOL-USD' })).toBe('SOL');
        expect(baseOf({ ticker: 'USDT' })).toBe('USDT'); // never emptied
    });
});
