import { describe, it, expect } from 'vitest';
import { Mt5Provider } from '../src/data/providers/mt5/Mt5Provider';
import { mt5SymbolIcon } from '../src/data/providers/mt5/symbol-icons';

const decode = (url: string | undefined): string => (url?.startsWith('data:image/svg+xml,') ? decodeURIComponent(url.slice('data:image/svg+xml,'.length)) : (url ?? ''));
const isSvg = (url: string | undefined): boolean => Boolean(url?.startsWith('data:image/svg+xml,'));
const isDual = (url: string | undefined): boolean => isSvg(url) && decode(url).includes('mask="url(#m)"');
const isSingle = (url: string | undefined): boolean => isSvg(url) && !decode(url).includes('mask="url(#m)"');
const labelOf = (url: string | undefined): string | undefined => decode(url).match(/>([^<]{1,4})<\/text>/)?.[1];

describe('MT5 symbol icons', () => {
    it.each([
        // One broker's own names, types and descriptions, as the terminal lists them.
        ['NAS100', 'index', 'NASDAQ 100 Index', 'single', '100'],
        ['SP500', 'index', "Standard and Poor's 500 Index", 'single', '500'],
        ['US30', 'index', 'US Dow Jones 30 Index', 'single', '30'],
        ['US2000', 'index', 'US Small Cap 2000 Index', 'single', '2K'],
        ['DAX40', 'index', 'Frankfurt Stock Exchange Index', 'dual', '40'],
        ['UK100', 'index', 'FTSE 100 Index', 'dual', '100'],
        ['JPN225', 'index', 'Japan Nikkei 225 Index', 'dual', '225'],
        ['HSIHKD', 'index', 'Hang Seng 50 Index', 'dual', '50'],
        ['ASXAUD', 'index', 'Australia 200 Index', 'dual', '200'],
        ['IBXEUR', 'index', 'IBEX 35 Index - Spain 35 Cash', 'dual', '35'],
        ['F40EUR', 'index', 'French Stock Market Index', 'dual', '40'],
        ['ESXEUR', 'index', 'Europe 50 Index', 'dual', '50'],
        ['EURUSD', 'forex', 'Euro vs US Dollar', 'dual', undefined],
        ['USDJPY', 'forex', 'US Dollar vs Japanese Yen', 'dual', undefined],
        ['BTCUSD', 'crypto', 'Bitcoin vs. US Dollar', 'single', undefined],
        ['DOGUSD', 'crypto', 'Doge Coin vs US Dollar', 'single', 'D'],
        ['ETHEUR', 'crypto', 'Ethereum vs Euro', 'single', undefined],
        ['XAUUSD', 'commodity', 'Gold vs US Dollar', 'dual', undefined],
        ['XAGEUR', 'commodity', 'Silver (one troy ounce) vs Euro', 'dual', undefined],
        ['CUCUSD', 'commodity', 'Copper vs US Dollar', 'dual', 'Cu'],
        ['XBRUSD', 'commodity', 'UK Brent Spot vs. US Dollar', 'dual', undefined],
        ['NGCUSD', 'commodity', 'US Natural Gas Spot vs. US Dollar', 'single', undefined],
    ] as const)('%s (%s) gets its %s vector icon', (ticker, type, description, shape, label) => {
        const icon = mt5SymbolIcon({ ticker, type, description });
        expect(isSvg(icon)).toBe(true);
        expect(shape === 'dual' ? isDual(icon) : isSingle(icon)).toBe(true);
        if (label !== undefined) expect(labelOf(icon)).toBe(label);
    });

    it('reads the ticker alone before the symbol list arrives, past account-type suffixes', () => {
        expect(labelOf(mt5SymbolIcon({ ticker: 'NAS100' }))).toBe('100');
        expect(labelOf(mt5SymbolIcon({ ticker: 'USTEC' }))).toBe('100');
        expect(labelOf(mt5SymbolIcon({ ticker: 'US500' }))).toBe('500');
        expect(isDual(mt5SymbolIcon({ ticker: 'GER40.cash' }))).toBe(true);
        expect(isDual(mt5SymbolIcon({ ticker: 'GBPJPYm' }))).toBe(true);
        expect(isSingle(mt5SymbolIcon({ ticker: 'BTCUSD#' }))).toBe(true);
        expect(isDual(mt5SymbolIcon({ ticker: 'XAUUSD.r' }))).toBe(true);
    });

    it('tells pairs with the same base currency and metals in different quotes apart', () => {
        const eur = ['EURUSD', 'EURGBP', 'EURJPY'].map((ticker) => mt5SymbolIcon({ ticker, type: 'forex' }));
        expect(new Set(eur).size).toBe(eur.length);
        expect(mt5SymbolIcon({ ticker: 'XAUUSD', type: 'commodity' })).not.toBe(mt5SymbolIcon({ ticker: 'XAUEUR', type: 'commodity' }));
    });

    it('tells indices of one market apart', () => {
        const us = ['NAS100', 'SP500', 'US30', 'US2000'].map((ticker) => mt5SymbolIcon({ ticker, type: 'index' }));
        expect(new Set(us).size).toBe(us.length);
        expect(isSingle(mt5SymbolIcon({ ticker: 'USMID', type: 'index', description: 'US Midcap Index' }))).toBe(true);
    });

    it('falls back to CDN for long-tail crypto coins and initials where unknown', () => {
        expect(mt5SymbolIcon({ ticker: 'PEPEUSD', type: 'crypto' })).toBe('https://crypto-icons.ledger.com/PEPE.png');
        expect(mt5SymbolIcon({ ticker: 'AAPL', type: 'stock', description: 'Apple Inc' })).toBeUndefined();
        expect(mt5SymbolIcon({ ticker: 'XYZ123' })).toBeUndefined();
        // A pair's description names a currency, not a stock market.
        expect(isDual(mt5SymbolIcon({ ticker: 'EURUSD', type: 'cfd', description: 'Euro vs US Dollar' }))).toBe(true);
    });

    it('is what the provider resolves', () => {
        expect(new Mt5Provider({ WebSocket: undefined }).resolveSymbolIcon({ ticker: 'EURUSD', type: 'forex' })).toBe(
            mt5SymbolIcon({ ticker: 'EURUSD', type: 'forex' }),
        );
    });
});
