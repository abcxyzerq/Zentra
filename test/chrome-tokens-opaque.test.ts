// @vitest-environment jsdom
import { describe, it, expect } from 'vitest';
import { applyChromeTokens } from '../src/renderers/shared/theme-tokens';
import { DARK_THEME } from '../src/core/theme';

const themeIdFor = (background: string): string | null => {
    const el = document.createElement('div');
    document.body.append(el);
    applyChromeTokens(el, { ...DARK_THEME, background });
    return el.getAttribute('data-vela-theme');
};

describe('chrome floating over the chart', () => {
    it('takes an opaque surface from a translucent chart background, so dialogs and panels stay readable', () => {
        expect(themeIdFor('#ffffff40')).toBe(themeIdFor('#ffffff'));
        expect(themeIdFor('rgba(239,245,251,0.3)')).toBe(themeIdFor('#eff5fb'));
    });
});
