// @vitest-environment jsdom
import { describe, it, expect, vi, afterEach } from 'vitest';
import { Toast } from '../src/widget/toast';

const host = (): HTMLElement => document.body.appendChild(document.createElement('div'));
/** The cards showing now (a dismissed one fades out before it leaves the page). */
const cards = (el: HTMLElement): HTMLElement[] => [...el.querySelectorAll<HTMLElement>('.vela-toast:not([data-leaving])')];

describe('notification cards', () => {
    afterEach(() => {
        vi.useRealTimers();
        document.body.replaceChildren();
    });

    it('shows each message as its own card, with its kind, and hides it on its timer', () => {
        vi.useFakeTimers();
        const el = host();
        const toast = new Toast(el);
        toast.show('Order placed', 'success', 3000);
        toast.show('Rejected', 'error', 5000);
        expect(cards(el).map((c) => [c.dataset.type, c.querySelector('.vela-toast-text')!.textContent])).toEqual([
            ['success', 'Order placed'],
            ['error', 'Rejected'],
        ]);
        vi.advanceTimersByTime(3000);
        expect(cards(el).map((c) => c.dataset.type)).toEqual(['error']);
        vi.advanceTimersByTime(2500);
        expect(el.querySelectorAll('.vela-toast')).toHaveLength(0); // faded out and gone from the page
    });

    it('a message already showing restarts its timer instead of stacking twice', () => {
        vi.useFakeTimers();
        const el = host();
        const toast = new Toast(el);
        toast.show('Reconnecting', 'info', 3000);
        vi.advanceTimersByTime(2000);
        toast.show('Reconnecting', 'info', 3000);
        expect(cards(el)).toHaveLength(1);
        vi.advanceTimersByTime(2000);
        expect(cards(el)).toHaveLength(1); // 4 s after the first, 2 s after the second
        vi.advanceTimersByTime(1000);
        expect(cards(el)).toHaveLength(0);
    });

    it('keeps at most four cards: the oldest leaves for a fifth', () => {
        const el = host();
        const toast = new Toast(el);
        for (let i = 1; i <= 5; i += 1) toast.show(`Message ${i}`, 'info', 0);
        expect(cards(el).map((c) => c.querySelector('.vela-toast-text')!.textContent)).toEqual(['Message 2', 'Message 3', 'Message 4', 'Message 5']);
    });

    it('the dismiss button closes its card; a card with no timer stays until then', () => {
        vi.useFakeTimers();
        const el = host();
        const toast = new Toast(el);
        toast.show('Sticky', 'info', 0);
        toast.show('Other', 'info', 0);
        vi.advanceTimersByTime(60_000);
        expect(cards(el)).toHaveLength(2);
        const close = cards(el)[0]!.querySelector('button')!;
        expect(close.getAttribute('aria-label')).toBe('Dismiss');
        close.click();
        expect(cards(el).map((c) => c.querySelector('.vela-toast-text')!.textContent)).toEqual(['Other']);
        toast.hide();
        expect(cards(el)).toHaveLength(0);
    });
});
