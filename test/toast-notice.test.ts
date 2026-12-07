// @vitest-environment jsdom
// A toast shows a line of text, or a notice with parts: title and symbol chip, then a side tag and detail.
import { describe, expect, it } from 'vitest';
import { Toast } from '../src/widget/toast';
import { tradeNotice } from '../desktop/trading/trade-feed';

describe('toast notices', () => {
    it('lays a notice out on two lines, its tag tinted by side', () => {
        const host = document.createElement('div');
        const toast = new Toast(host, undefined, (s) => (s === 'EURUSD' ? 'https://icons.example/eurusd.svg' : undefined));
        toast.show({ title: 'Stop loss modified on', symbol: 'EURUSD', tag: { text: 'Buy 1', side: 'buy' }, detail: 'at 1.08410' }, 'success', 0);
        const lines = host.querySelectorAll('.vela-toast-line');
        expect(lines).toHaveLength(2);
        expect(lines[0]!.textContent).toBe('Stop loss modified onEURUSD');
        expect(lines[0]!.querySelector('.vela-toast-chip img')?.getAttribute('src')).toBe('https://icons.example/eurusd.svg');
        const tag = lines[1]!.querySelector<HTMLElement>('.vela-toast-tag')!;
        expect([tag.textContent, tag.dataset.side]).toEqual(['Buy 1', 'buy']);
        expect(lines[1]!.textContent).toBe('Buy 1at 1.08410');
    });

    it('shows a repeated notice once, and plain text as before', () => {
        const host = document.createElement('div');
        const toast = new Toast(host);
        const notice = tradeNotice('Position closed on', 'XAUUSD', 'sell', 0.5);
        toast.show(notice, 'success', 0);
        toast.show({ ...notice }, 'success', 0);
        toast.show('Lost the connection to MetaTrader 5.', 'error', 0);
        const cards = host.querySelectorAll('.vela-toast');
        expect(cards).toHaveLength(2);
        expect(cards[0]!.querySelectorAll('.vela-toast-line')).toHaveLength(2);
        expect(cards[0]!.querySelector('.vela-toast-chip')!.textContent).toBe('XA' + 'XAUUSD');
        expect(cards[1]!.querySelector('.vela-toast-text')!.textContent).toBe('Lost the connection to MetaTrader 5.');
    });

    it('builds a trade notice with the price when there is one', () => {
        expect(tradeNotice('Market order executed on', 'EURUSD', 'sell', 1, '1.08410')).toEqual({
            title: 'Market order executed on',
            symbol: 'EURUSD',
            tag: { text: 'Sell 1', side: 'sell' },
            detail: 'at 1.08410',
        });
        expect(tradeNotice('Position closed on', 'EURUSD', 'buy', 2)).not.toHaveProperty('detail');
    });
});
