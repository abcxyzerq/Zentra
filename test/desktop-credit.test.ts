// @vitest-environment jsdom
import { describe, it, expect, afterEach } from 'vitest';
import { hideChartMark, installCredit } from '../desktop/shell/credit';
import { rendererDefaults, unregisterRendererDefaults } from '../src/plugin';
import { ATTRIBUTION_URL } from '../src/renderers/native/chrome/AttributionMark';

function shell(): HTMLElement {
    const root = document.createElement('div');
    root.innerHTML = '<div class="vela-widget-bottombar"><button class="vela-bb-range">1D</button><span class="vela-bb-spacer"></span><button class="vela-bb-tz">UTC</button></div>';
    return root;
}

describe('Vela credit in the desktop bottom bar', () => {
    afterEach(() => unregisterRendererDefaults('attribution'));

    it('takes the attribution mark off the charts', () => {
        expect(rendererDefaults().attribution).toBeUndefined();
        hideChartMark();
        expect(rendererDefaults().attribution).toBe(false);
    });

    it('names Vela and links to the project, left of the clock', () => {
        const root = shell();
        installCredit(root);
        const link = root.querySelector<HTMLAnchorElement>('.vela-bb-spacer + a.vd-credit');
        expect(link?.textContent).toBe('Vela™');
        expect(link?.href).toBe(ATTRIBUTION_URL);
        expect(link?.target).toBe('_blank');
        expect(link?.nextElementSibling?.className).toBe('vela-bb-tz');
    });

    it('adds nothing to a shell without a bottom bar', () => {
        const root = document.createElement('div');
        installCredit(root);
        expect(root.childElementCount).toBe(0);
    });
});
