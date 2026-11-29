import { describe, it, expect } from 'vitest';
import { Mt5Provider } from '../src/data/providers/mt5/Mt5Provider';
import { mt5SymbolIcon } from '../src/data/providers/mt5/symbol-icons';

const flag = (country: string) => `https://cdn.jsdelivr.net/npm/flag-icons@7.6.0/flags/1x1/${country}.svg`;
const coin = (base: string) => `https://crypto-icons.ledger.com/${base}.png`;
/** The drawn icon's element symbol or glyph, read back from its data URI. */
const drawn = (url: string | undefined) => (url?.startsWith('data:image/svg+xml,') ? decodeURIComponent(url).match(/>(\w{2,4})<\/text>|<path/)?.[1] ?? 'glyph' : url);

describe('MT5 symbol icons', () => {
    it.each([
        // One broker's own names, types and descriptions, as the terminal lists them.
        ['NAS100', 'index', 'NASDAQ 100 Index', 'NDX'],
        ['SP500', 'index', "Standard and Poor's 500 Index", 'SPX'],
        ['US30', 'index', 'US Dow Jones 30 Index', 'DJI'],
        ['US2000', 'index', 'US Small Cap 2000 Index', 'RUT'],
        ['DAX40', 'index', 'Frankfurt Stock Exchange Index', flag('de')],
        ['UK100', 'index', 'FTSE 100 Index', flag('gb')],
        ['JPN225', 'index', 'Japan Nikkei 225 Index', flag('jp')],
        ['HSIHKD', 'index', 'Hang Seng 50 Index', flag('hk')],
        ['ASXAUD', 'index', 'Australia 200 Index', flag('au')],
        ['IBXEUR', 'index', 'IBEX 35 Index - Spain 35 Cash', flag('es')],
        ['F40EUR', 'index', 'French Stock Market Index', flag('fr')],
        ['ESXEUR', 'index', 'Europe 50 Index', flag('eu')],
        ['EURUSD', 'forex', 'Euro vs US Dollar', flag('eu')],
        ['USDJPY', 'forex', 'US Dollar vs Japanese Yen', flag('us')],
        ['BTCUSD', 'crypto', 'Bitcoin vs. US Dollar', coin('BTC')],
        ['DOGUSD', 'crypto', 'Doge Coin vs US Dollar', coin('DOGE')],
        ['ETHEUR', 'crypto', 'Ethereum vs Euro', coin('ETH')],
        ['XAUUSD', 'commodity', 'Gold vs US Dollar', 'Au'],
        ['XAGEUR', 'commodity', 'Silver (one troy ounce) vs Euro', 'Ag'],
        ['CUCUSD', 'commodity', 'Copper vs US Dollar', 'Cu'],
        ['XBRUSD', 'commodity', 'UK Brent Spot vs. US Dollar', 'glyph'],
        ['NGCUSD', 'commodity', 'US Natural Gas Spot vs. US Dollar', 'glyph'],
    ])('%s (%s) gets its icon', (ticker, type, description, expected) => {
        expect(drawn(mt5SymbolIcon({ ticker, type, description }))).toBe(expected);
    });

    it('reads the ticker alone before the symbol list arrives, past account-type suffixes', () => {
        expect(drawn(mt5SymbolIcon({ ticker: 'NAS100' }))).toBe('NDX');
        expect(drawn(mt5SymbolIcon({ ticker: 'USTEC' }))).toBe('NDX');
        expect(drawn(mt5SymbolIcon({ ticker: 'US500' }))).toBe('SPX');
        expect(mt5SymbolIcon({ ticker: 'GER40.cash' })).toBe(flag('de'));
        expect(mt5SymbolIcon({ ticker: 'GBPJPYm' })).toBe(flag('gb'));
        expect(mt5SymbolIcon({ ticker: 'BTCUSD#' })).toBe(coin('BTC'));
        expect(drawn(mt5SymbolIcon({ ticker: 'XAUUSD.r' }))).toBe('Au');
    });

    it('tells indices of one market apart', () => {
        const us = ['NAS100', 'SP500', 'US30', 'US2000'].map((ticker) => mt5SymbolIcon({ ticker, type: 'index' }));
        expect(new Set(us).size).toBe(us.length);
        expect(mt5SymbolIcon({ ticker: 'USMID', type: 'index', description: 'US Midcap Index' })).toBe(flag('us'));
    });

    it('leaves the initials badge where it cannot tell', () => {
        expect(mt5SymbolIcon({ ticker: 'AAPL', type: 'stock', description: 'Apple Inc' })).toBeUndefined();
        expect(mt5SymbolIcon({ ticker: 'XYZ123' })).toBeUndefined();
        // A pair's description names a currency, not a stock market.
        expect(mt5SymbolIcon({ ticker: 'EURUSD', type: 'cfd', description: 'Euro vs US Dollar' })).toBe(flag('eu'));
    });

    it('is what the provider resolves', () => {
        expect(new Mt5Provider({ WebSocket: undefined }).resolveSymbolIcon({ ticker: 'EURUSD', type: 'forex' })).toBe(flag('eu'));
    });
});
