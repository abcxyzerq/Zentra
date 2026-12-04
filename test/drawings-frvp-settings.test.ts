// @vitest-environment jsdom
// A fixed range volume profile's settings offer the same profile rows as an anchored one, and
// switching Values on reaches the drawing.
import { describe, expect, it } from 'vitest';
import { createDrawing, FixedRangeVolumeProfile } from '../src/core/drawings';
import { DARK_THEME } from '../src/core/theme';
import { createTranslator } from '../src/plugin';
import type { SettingsActions } from '../src/renderers/native/drawings/DrawingSettingsPopup';
import { buildProfileSection } from '../src/renderers/native/drawings/DrawingSettingsSections';

const english = createTranslator({ locale: 'en' });

describe('fixed range volume profile settings', () => {
    it('shows the profile, values, volume and placement rows', () => {
        const d = createDrawing('fixedrangevp', { paneId: 'price' }) as FixedRangeVolumeProfile;
        const patches: Array<Record<string, unknown>> = [];
        const actions = { resolve: () => d, patch: (p: Record<string, unknown>) => patches.push(p) } as unknown as SettingsActions;
        const grid = document.body.appendChild(document.createElement('div'));
        buildProfileSection(grid, d, actions, DARK_THEME as never, (m, v) => english.t(m, v));
        const text = grid.textContent ?? '';
        for (const label of ['Row Size', 'Value Area Volume', 'Width (% of the box)', 'Volume profile', 'Values', 'Volume', 'Placement', 'Labels on price scale']) {
            expect(text).toContain(label);
        }
        expect(text).not.toContain('Anchor');
        // The second switch is Values, after Volume profile.
        grid.querySelectorAll<HTMLInputElement>('input[type=checkbox]')[1]!.click();
        expect(patches).toContainEqual({ 'frvp.showValues': true });
    });
});
