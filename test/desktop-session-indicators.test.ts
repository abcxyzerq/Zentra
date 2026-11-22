// A saved desktop workspace that ran the script gets the killzones and higher-timeframe candles that
// left it, once, with the settings and visibility the script had.
import { describe, it, expect } from 'vitest';
import { addSessionIndicators } from '../desktop/indicators';

function store(doc: unknown) {
    let value: string | null = JSON.stringify(doc);
    return { storage: { get: () => value, set: (_k: string, v: string) => void (value = v) }, read: () => JSON.parse(value!) };
}

describe('saved workspaces', () => {
    it('adds both indicators where the script runs, carrying its settings over', async () => {
        const { storage, read } = store({
            charts: [
                { id: 'c1', indicators: { manifest: [{ name: 'indexlibraryy', inputs: { use_nylu: false, 'HTF 6      ': false, htf_5: '1W', i_settings_bear_body: '#FF0000FF', buffer: 3 } }], natives: ['volume'] } },
                { id: 'c2', indicators: { manifest: [{ name: 'indexlibraryy', hidden: true }], natives: [] } },
                { id: 'c3', indicators: { manifest: [], natives: [] } },
            ],
        });
        await addSessionIndicators(storage, 'k');
        const charts = read().charts;
        expect(charts[0].indicators.natives).toEqual([
            'volume',
            { type: 'killzones', inputs: { use_nylu: false } },
            { type: 'htf-candles', inputs: { htf6_show: false, htf_5: 'W', bear_body: '#FF0000FF' } },
        ]);
        expect(charts[1].indicators.natives).toEqual([
            { type: 'killzones', hidden: true },
            { type: 'htf-candles', hidden: true },
        ]);
        expect(charts[2].indicators.natives).toEqual([]);
    });

    it('runs once, so indicators removed later stay removed', async () => {
        const { storage, read } = store({ charts: [{ id: 'c1', indicators: { manifest: ['indexlibraryy'], natives: [] } }] });
        await addSessionIndicators(storage, 'k');
        expect(read().charts[0].indicators.natives).toEqual(['killzones', 'htf-candles']);
        const doc = read();
        doc.charts[0].indicators.natives = [];
        storage.set('k', JSON.stringify(doc));
        await addSessionIndicators(storage, 'k');
        expect(read().charts[0].indicators.natives).toEqual([]);
    });

    it('reaches the saved layouts too', async () => {
        const { storage, read } = store({ presets: [{ name: 'a', state: { charts: [{ id: 'c1', indicators: { manifest: ['indexlibraryy'], natives: [] } }] } }] });
        await addSessionIndicators(storage, 'k');
        expect(read().presets[0].state.charts[0].indicators.natives).toEqual(['killzones', 'htf-candles']);
    });
});
