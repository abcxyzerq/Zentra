import { describe, expect, it } from 'vitest';
import { pairedSymbol } from '../desktop/indicators/pairs';
import { equivalentTicker, servedSymbol } from '../desktop/indicators/symbol-alias';

const LISTED = ['USTECc', 'US500c', 'XAUUSDc', 'XAGUSDc', 'BTCUSDc', 'ETHUSDc', 'USDJPYc', 'EURUSDc', 'EURJPYc'];

describe('symbols across brokers', () => {
    it('finds the same market under another broker name or suffix', () => {
        expect(equivalentTicker('NAS100', LISTED)).toBe('USTECc');
        expect(equivalentTicker('mt5:SP500.r', LISTED)).toBe('US500c');
        expect(equivalentTicker('XAUUSD', LISTED)).toBe('XAUUSDc');
        expect(equivalentTicker('btcusd', LISTED)).toBe('BTCUSDc');
        expect(equivalentTicker('USDJPY', LISTED)).toBe('USDJPYc');
        expect(equivalentTicker('GBPUSD', LISTED)).toBeNull();
        expect(equivalentTicker('US30', LISTED)).toBeNull();
    });

    it('keeps a served symbol and maps an unserved one with its provider prefix', () => {
        const data = {
            resolve: (s: string) => (LISTED.includes(s.replace(/^mt5:/, '')) ? { provider: 'mt5', ticker: s.replace(/^mt5:/, '') } : null),
            symbols: () => LISTED.map((ticker) => ({ ticker })),
        };
        expect(servedSymbol(data, 'mt5:XAUUSDc')).toBe('mt5:XAUUSDc');
        expect(servedSymbol(data, 'mt5:NAS100')).toBe('mt5:USTECc');
        expect(servedSymbol(data, 'NAS100')).toBe('USTECc');
        expect(servedSymbol(data, 'mt5:GBPUSD')).toBeNull();
    });

    it('pairs a renamed index with its partner, which then maps to the account', () => {
        expect(pairedSymbol('USTECc')).toBe('US500c');
        expect(equivalentTicker(pairedSymbol('USTECc')!, LISTED)).toBe('US500c');
    });
});
