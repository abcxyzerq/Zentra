// @vitest-environment jsdom
import { describe, it, expect, afterEach } from 'vitest';
import { installChartCredit } from '../desktop/shell/credit';
import { rendererDefaults, unregisterRendererDefaults } from '../src/plugin';
import { ATTRIBUTION_URL } from '../src/renderers/native/chrome/AttributionMark';

describe('Vela credit in the desktop charts', () => {
    afterEach(() => unregisterRendererDefaults('attribution'));

    it('replaces the attribution mark with a credit that names Vela and links to the project', () => {
        expect(rendererDefaults().attribution).toBeUndefined();
        installChartCredit();
        const html = rendererDefaults().attribution;
        expect(typeof html).toBe('string');
        const host = document.createElement('div');
        host.innerHTML = html as string;
        const link = host.querySelector<HTMLAnchorElement>('a.vd-credit');
        expect(link?.textContent).toBe('Vela™');
        expect(link?.href).toBe(ATTRIBUTION_URL);
        expect(link?.target).toBe('_blank');
    });
});
