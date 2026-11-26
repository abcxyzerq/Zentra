import { describe, it, expect } from 'vitest';
import { onTabContent } from '../desktop/shell/layouts';
import type { VelaWorkspace, WorkspaceState } from '../src/workspace';

const tab = (state: Partial<WorkspaceState>) => ({ getState: () => ({ version: 1, layout: '1', charts: [], ...state }) }) as unknown as VelaWorkspace;

describe('desktop layout presets', () => {
    it('bring the preset’s settings to the focused chart only, on the tab’s own grid', () => {
        const ws = tab({
            layout: '2h',
            activeCellId: 'c2',
            charts: [
                { id: 'c1', symbol: 'XAUUSD', provider: 'mt5', timeframe: '15', drawings: { d: 1 } },
                { id: 'c2', symbol: 'GBPUSD', provider: 'mt5', timeframe: '60', drawings: { d: 2 } },
            ],
        });
        const indicators = { manifest: [{ name: 'indexlibraryy', inputs: { len: 21 } }], natives: [{ type: 'rsi', inputs: { length: 9 } }] };
        const preset = {
            version: 1,
            layout: '1',
            activeCellId: 'c9',
            charts: [
                { id: 'c1', symbol: 'EURUSD', timeframe: 'D' },
                { id: 'c9', symbol: 'EURUSD', provider: 'other', timeframe: '240', indicators, drawings: { old: 1 } },
            ],
        };
        const next = onTabContent(ws, preset) as WorkspaceState;
        expect(next.layout).toBe('2h');
        expect(next.activeCellId).toBe('c2');
        expect(next.charts[0]).toEqual({ id: 'c1', symbol: 'XAUUSD', provider: 'mt5', timeframe: '15', drawings: { d: 1 } }); // untouched
        expect(next.charts[1]).toEqual({ id: 'c2', symbol: 'GBPUSD', provider: 'mt5', timeframe: '240', indicators, drawings: { d: 2 } });
        expect(preset.charts[1]!.symbol).toBe('EURUSD'); // the saved preset is left as it was
    });
});
