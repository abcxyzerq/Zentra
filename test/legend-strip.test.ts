// @vitest-environment jsdom
import { describe, it, expect, vi, afterEach } from 'vitest';
import { Statusline } from '../src/widget/statusline';
import { legendStripsProviderFor, registerLegendStrip, type LegendStripItem, type WidgetContext } from '../src/widget/contributions';
import type { Vela } from '../src/Vela';

const chart = { i18n: null } as unknown as Vela;
const ctx = { host: document.body } as unknown as WidgetContext;

function mount(): { host: HTMLElement; line: Statusline; strip: () => HTMLElement | null } {
    const host = document.createElement('div');
    document.body.append(host);
    const line = new Statusline(host, 'EURUSD');
    return { host, line, strip: () => host.querySelector<HTMLElement>('.vela-sl-strip') };
}

describe('legend strips', () => {
    const offs: Array<() => void> = [];
    afterEach(() => {
        for (const off of offs.splice(0)) off();
        document.body.replaceChildren();
    });

    it('sit after the status line with their controls in order, and move the indicator legend down', () => {
        const run = vi.fn();
        offs.push(registerLegendStrip({
            id: 'trade',
            items: () => [
                { type: 'button', id: 'sell', label: 'Sell', value: '1.0850', color: 'red', run },
                { type: 'number', id: 'size', value: 1, unit: '%', caption: '12', onChange: () => {} },
                { type: 'button', id: 'buy', label: 'Buy', value: '1.0851', color: 'blue', run },
            ],
        }));
        const { host, line, strip } = mount();
        line.setStrips(legendStripsProviderFor(chart, () => ctx));
        const el = strip()!;
        expect(el.previousElementSibling?.classList.contains('vela-statusline')).toBe(true);
        expect(el.hidden).toBe(false);
        expect([...el.children].map((c) => c.textContent)).toEqual(['1.0850Sell', '12%', '1.0851Buy']);
        expect(host.style.getPropertyValue('--_sl-strip')).not.toBe('');
        (el.children[2] as HTMLButtonElement).click();
        expect(run).toHaveBeenCalledWith(ctx, chart);
    });

    it('updates its controls in place when the host says its state changed, keeping the typing in a focused field', () => {
        let price = '1.0850';
        let size = 1;
        let changed = (): void => {};
        const onChange = vi.fn();
        offs.push(registerLegendStrip({
            id: 'trade',
            items: (): LegendStripItem[] => [
                { type: 'button', id: 'sell', label: 'Sell', value: price, run: () => {} },
                { type: 'number', id: 'size', value: size, onChange },
            ],
            subscribe: (_c, _chart, cb) => {
                changed = cb;
                return () => { changed = () => {}; };
            },
        }));
        const { line, strip } = mount();
        line.setStrips(legendStripsProviderFor(chart, () => ctx));
        const button = strip()!.children[0]!;
        const input = strip()!.querySelector('input')!;
        price = '1.0855';
        changed();
        expect(strip()!.children[0]).toBe(button);
        expect(button.textContent).toBe('1.0855Sell');
        // A quote-only change keeps the strip where it is: placing it measures layout.
        const measure = vi.spyOn(window, 'getComputedStyle');
        price = '1.0860';
        changed();
        expect(measure).not.toHaveBeenCalled();
        measure.mockRestore();

        input.focus();
        input.value = '2.5';
        size = 3; // the host changed it meanwhile: the field under the user's typing stays
        changed();
        expect(input.value).toBe('2.5');
        input.dispatchEvent(new Event('change'));
        expect(onChange).toHaveBeenCalledWith(ctx, chart, 2.5);

        input.value = '-1'; // not a size: the field goes back to the host's value
        input.dispatchEvent(new Event('change'));
        expect(onChange).toHaveBeenCalledTimes(1);
        expect(input.value).toBe('3');
    });

    it('hides, and gives the legend its place back, when no strip has controls; unsubscribes on destroy', () => {
        let show = true;
        let changed = (): void => {};
        const off = vi.fn();
        offs.push(registerLegendStrip({
            id: 'trade',
            items: () => (show ? [{ type: 'button', id: 'b', label: 'Buy', run: () => {} }] : null),
            subscribe: (_c, _chart, cb) => {
                changed = cb;
                return off;
            },
        }));
        const { host, line, strip } = mount();
        line.setStrips(legendStripsProviderFor(chart, () => ctx));
        show = false;
        changed();
        expect(strip()!.hidden).toBe(true);
        expect(host.style.getPropertyValue('--_sl-strip')).toBe('');
        line.destroy();
        expect(off).toHaveBeenCalled();
        expect(strip()).toBeNull();
    });

    it('shows nothing on a chart no strip is registered for', () => {
        const { line, strip } = mount();
        line.setStrips(legendStripsProviderFor(chart, () => ctx));
        expect(strip()).toBeNull();
    });
});
