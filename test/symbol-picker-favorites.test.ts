// @vitest-environment jsdom
// Starred symbols in the symbol search: each row carries a star, a press stars or unstars the
// row without picking it or moving it, and the starred rows that match lead the list, in
// starring order, from the next query or open on.
import { describe, it, expect, beforeAll, afterEach } from 'vitest';

(globalThis as { CSS?: unknown }).CSS ??= { escape: (v: string) => v };
(globalThis as { ResizeObserver?: unknown }).ResizeObserver ??= class {
    observe() {}
    unobserve() {}
    disconnect() {}
};

import { SymbolPicker, pickedSymbol } from '../src/widget/symbol-picker';
import type { SymbolDescriptor } from '../src/core/ports/DataProvider';

beforeAll(() => {
    Element.prototype.animate ??= (() => ({ cancel() {}, finish() {}, addEventListener() {} })) as unknown as Element['animate'];
    Element.prototype.scrollIntoView ??= () => undefined;
});

const POOL: SymbolDescriptor[] = ['EURUSD', 'GBPUSD', 'USDJPY', 'XAUUSD'].map((ticker) => ({ ticker, provider: 'mt5', type: 'forex' }));

const pickers: SymbolPicker[] = [];
afterEach(() => {
    for (const p of pickers.splice(0)) p.destroy();
    document.body.replaceChildren();
});

/** The dialog opens and closes on its own tick; wait for it. */
const settled = () => new Promise<void>((r) => setTimeout(r, 50));

async function open(favorites: string[], picked: string[] = []) {
    const host = document.createElement('div');
    document.body.append(host);
    const picker = new SymbolPicker({
        host,
        onSelect: (s) => picked.push(s),
        favorites: () => favorites,
        onFavoriteToggle: (s) => {
            const i = favorites.indexOf(s);
            if (i >= 0) favorites.splice(i, 1);
            else favorites.push(s);
        },
    });
    pickers.push(picker);
    picker.setSource(() => POOL);
    picker.open();
    await settled();
    const rows = () => [...document.querySelectorAll<HTMLElement>('.vela-sp-row')];
    const tickers = () => rows().map((r) => r.dataset.ticker);
    const star = (ticker: string) => rows().find((r) => r.dataset.ticker === ticker)!.querySelector<HTMLButtonElement>('.vela-sp-star')!;
    return { picker, rows, tickers, star };
}

describe('symbol search favorites', () => {
    it('lists the starred symbols first, in the order they were starred', async () => {
        const { tickers, star } = await open(['mt5:XAUUSD', 'mt5:GBPUSD']);
        expect(tickers()).toEqual(['XAUUSD', 'GBPUSD', 'EURUSD', 'USDJPY']);
        expect(star('XAUUSD').getAttribute('aria-pressed')).toBe('true');
        expect(star('EURUSD').getAttribute('aria-pressed')).toBe('false');
    });

    it('stars and unstars a row without picking it, closing the search or moving the row', async () => {
        const favorites: string[] = [];
        const picked: string[] = [];
        const { picker, tickers, star } = await open(favorites, picked);
        star('USDJPY').click();
        expect(favorites).toEqual(['mt5:USDJPY']);
        expect(star('USDJPY').getAttribute('aria-pressed')).toBe('true');
        expect(picked).toEqual([]);
        expect(picker.isOpen).toBe(true);
        expect(tickers()).toEqual(['EURUSD', 'GBPUSD', 'USDJPY', 'XAUUSD']);
        picker.close();
        await settled();
        picker.open();
        await settled();
        expect(tickers()[0]).toBe('USDJPY');
        star('USDJPY').click();
        expect(favorites).toEqual([]);
    });

    it('keeps the query: a starred symbol that does not match stays out', async () => {
        const { picker, tickers } = await open(['mt5:XAUUSD']);
        const input = document.querySelector<HTMLInputElement>('.vela-sp-input')!;
        input.value = 'USD';
        input.dispatchEvent(new Event('input'));
        expect(tickers()[0]).toBe('XAUUSD');
        input.value = 'GBP';
        input.dispatchEvent(new Event('input'));
        expect(tickers()).toEqual(['GBPUSD']);
        expect(picker.isOpen).toBe(true);
    });

    it('saves a favorite under the symbol a pick commits', () => {
        expect(pickedSymbol({ ticker: 'AAPL', prefix: 'NASDAQ', provider: 'x' })).toBe('NASDAQ:AAPL');
        expect(pickedSymbol({ ticker: 'EURUSD' })).toBe('EURUSD');
    });
});
