import { describe, it, expect } from 'vitest';
import { onTabContent } from '../desktop/layouts';
import type { VelaWorkspace, WorkspaceState } from '../src/workspace';

const tab = (state: Partial<WorkspaceState>) => ({ getState: () => ({ version: 1, layout: '1', charts: [], ...state }) }) as unknown as VelaWorkspace;

describe('desktop layout presets', () => {
    it('keep the tab’s symbols and drawings, and bring the preset’s indicators with their inputs', () => {
        const ws = tab({
            activeCellId: 'c2',
            charts: [
                { id: 'c1', symbol: 'XAUUSD', provider: 'mt5', timeframe: '15', drawings: { d: 1 } },
                { id: 'c2', symbol: 'GBPUSD', timeframe: '60' },
            ],
        });
        const indicators = { manifest: [{ name: 'indexlibraryy', inputs: { len: 21 } }], natives: [{ type: 'rsi', inputs: { length: 9 } }] };
        const preset = {
            version: 1,
            layout: '2h',
            charts: [
                { id: 'c1', symbol: 'EURUSD', provider: 'other', timeframe: '240', indicators, drawings: { old: 1 } },
                { id: 'c3', symbol: 'USDJPY', timeframe: 'D' },
            ],
        };
        const next = onTabContent(ws, preset) as WorkspaceState;
        expect(next.charts[0]).toMatchObject({ id: 'c1', symbol: 'XAUUSD', provider: 'mt5', timeframe: '240', indicators, drawings: { d: 1 } });
        // A chart the tab lacks opens on the active chart's symbol, without drawings.
        expect(next.charts[1]).toEqual({ id: 'c3', symbol: 'GBPUSD', timeframe: 'D' });
        expect(preset.charts[0]!.symbol).toBe('EURUSD'); // the saved preset is left as it was
    });
});
