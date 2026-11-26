// @vitest-environment jsdom
import { describe, it, expect, beforeEach } from 'vitest';
import { entryValue, exitValue, initialStop, registerTradeSettings, tradeDisplay } from '../desktop/trading/trade-display';
import { settingsSectionsFor } from '../src/widget/contributions';
import type { Vela } from '../src/Vela';

describe('values on trade lines', () => {
    it('reads a stop loss and take profit in R against the risk to the stop', () => {
        expect(exitValue('r', 'buy', 100, 120, 90)).toBe('+2.00R');
        expect(exitValue('r', 'buy', 100, 90, 90)).toBe('−1.00R');
        expect(exitValue('r', 'sell', 100, 85, 110)).toBe('+1.50R');
        // No stop on the losing side: R cannot be measured, the money estimate shows.
        expect(exitValue('r', 'buy', 100, 120, 0)).toBeNull();
        expect(exitValue('r', 'buy', 100, 120, 105)).toBeNull();
    });

    it('reads an exit in percent as the price move from the entry', () => {
        expect(exitValue('percent', 'buy', 200, 201, 0)).toBe('+0.50%');
        expect(exitValue('percent', 'sell', 200, 201, 0)).toBe('−0.50%');
        expect(exitValue('money', 'buy', 200, 201, 199)).toBeNull();
    });

    it("reads an open position's entry as the R reached or the way to the take profit", () => {
        expect(entryValue('r', 'buy', 100, 105, 90, 0)).toBe('+0.50R');
        expect(entryValue('r', 'sell', 100, 104, 110, 0)).toBe('−0.40R');
        expect(entryValue('percent', 'buy', 100, 105, 0, 120)).toBe('25% to TP');
        expect(entryValue('percent', 'sell', 100, 102, 0, 90)).toBe('-20% to TP');
        expect(entryValue('percent', 'buy', 100, 105, 0, 0)).toBeNull(); // no target: the profit shows
        expect(entryValue('money', 'buy', 100, 105, 90, 120)).toBeNull();
    });
});

describe('the Trading tab of the chart settings', () => {
    beforeEach(() => localStorage.clear());

    it('switches one-click trading and the line values, kept across restarts', () => {
        const off = registerTradeSettings();
        const [section] = settingsSectionsFor({} as Vela).filter((s) => s.id === 'desktop.trading');
        expect(section?.placement).toBe('end');
        const toggle = section!.rows.find((r) => r.id === 'one-click');
        const select = section!.rows.find((r) => r.id === 'line-values');
        if (toggle?.kind !== 'toggle' || select?.kind !== 'select') throw new Error('rows');
        let changes = 0;
        const unsub = tradeDisplay.on(() => { changes += 1; });
        expect(toggle.get()).toBe(true);
        toggle.set(false);
        select.set('r');
        expect(tradeDisplay.get()).toMatchObject({ oneClick: false, lineValues: 'r' });
        expect(changes).toBe(2);
        expect(JSON.parse(localStorage.getItem('vela-desktop-trade-display')!)).toMatchObject({ oneClick: false, lineValues: 'r' });
        unsub();
        off();
        expect(settingsSectionsFor({} as Vela).some((s) => s.id === 'desktop.trading')).toBe(false);
    });
});

describe('the execution sound settings', () => {
    beforeEach(() => localStorage.clear());

    it('switches the sound, sets its volume and picks a sound for each kind of fill', () => {
        const off = registerTradeSettings();
        const [section] = settingsSectionsFor({} as Vela).filter((s) => s.id === 'desktop.trading');
        const toggle = section!.rows.find((r) => r.id === 'execution-sound');
        const sl = section!.rows.find((r) => r.id === 'sl-sound');
        if (toggle?.kind !== 'toggle' || !toggle.slider || sl?.kind !== 'select') throw new Error('rows');
        toggle.set(false);
        toggle.slider.set(25);
        sl.set('punch');
        sl.set('not-a-sound');
        expect(tradeDisplay.get()).toMatchObject({ sound: false, volume: 25, slSound: 'punch', entrySound: 'order-filled' });
        expect(sl.options.map((o) => (typeof o === 'string' ? o : o[0]))).toContain('level-up');
        off();
    });
});

describe('the stop a position started with', () => {
    beforeEach(() => localStorage.clear());

    it('stays 1R after the stop moves to break-even', () => {
        expect(initialStop(7, 'buy', 100, 90)).toBe(90);
        expect(initialStop(7, 'buy', 100, 100)).toBe(90); // moved to break-even
        expect(exitValue('r', 'buy', 100, 100, initialStop(7, 'buy', 100, 100))).toBe('+0.00R');
        expect(entryValue('r', 'buy', 100, 105, initialStop(7, 'buy', 100, 100), 0)).toBe('+0.50R');
    });

    it('waits for a stop on the losing side before it remembers one', () => {
        expect(initialStop(8, 'sell', 100, 0)).toBe(0);
        expect(initialStop(8, 'sell', 100, 95)).toBe(95); // in profit: nothing to remember yet
        expect(initialStop(8, 'sell', 100, 110)).toBe(110);
        expect(initialStop(8, 'sell', 100, 100)).toBe(110);
    });
});
