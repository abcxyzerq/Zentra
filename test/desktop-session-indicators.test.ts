// A saved desktop workspace that ran the script gets the native indicators that replaced it, once,
// with the settings and visibility the script had, and the script leaves the chart.
import { describe, it, expect } from 'vitest';
import { addSessionIndicators } from '../desktop/indicators';

function store(doc: unknown) {
    let value: string | null = JSON.stringify(doc);
    return { storage: { get: () => value, set: (_k: string, v: string) => void (value = v) }, read: () => JSON.parse(value!) };
}

const REST = ['desktop.session-levels', 'desktop.cisd', 'desktop.opening-gaps'];

describe('saved workspaces', () => {
    it('adds every indicator where the script runs, carrying its settings over', async () => {
        const { storage, read } = store({
            charts: [
                {
                    id: 'c1',
                    indicators: {
                        manifest: [
                            {
                                name: 'indexlibraryy',
                                inputs: {
                                    max_days: 4,
                                    use_nylu: false,
                                    'HTF 6      ': false,
                                    htf_5: '1W',
                                    i_settings_bear_body: '#FF0000FF',
                                    buffer: 3,
                                    bullishBreakColor: '#33eb70',
                                    max_week: 1,
                                    i_NDOG_settings_extend: 'Any that is near current price',
                                    'NDOG RTH     ': false,
                                },
                            },
                            { name: 'other' },
                        ],
                        natives: ['volume'],
                    },
                },
                { id: 'c2', indicators: { manifest: [{ name: 'indexlibraryy', hidden: true }], natives: [] } },
                { id: 'c3', indicators: { manifest: [], natives: [] } },
            ],
        });
        await addSessionIndicators(storage, 'k');
        const charts = read().charts;
        expect(charts[0].indicators.manifest).toEqual([{ name: 'other' }]);
        expect(charts[0].indicators.natives).toEqual([
            'volume',
            { type: 'killzones', inputs: { max_days: 4, use_nylu: false } },
            { type: 'htf-candles', inputs: { htf6_show: false, htf_5: 'W', bear_body: '#FF0000FF' } },
            { type: 'desktop.session-levels', inputs: { max_days: 4 } },
            { type: 'desktop.cisd', inputs: { bullishBreakColor: '#33eb70' } },
            { type: 'desktop.opening-gaps', inputs: { buffer: 3, max_week: 1, i_NDOG_settings_extend: 'Any that is near current price', ndogrth_show: false } },
        ]);
        expect(charts[1].indicators.manifest).toEqual([]);
        expect(charts[1].indicators.natives).toEqual([
            { type: 'killzones', hidden: true },
            { type: 'htf-candles', hidden: true },
            ...REST.map((type) => ({ type, hidden: true })),
        ]);
        expect(charts[2].indicators.natives).toEqual([]);
    });

    it('runs once, so indicators removed later stay removed', async () => {
        const { storage, read } = store({ charts: [{ id: 'c1', indicators: { manifest: ['indexlibraryy'], natives: [] } }] });
        await addSessionIndicators(storage, 'k');
        expect(read().charts[0].indicators.natives).toEqual(['killzones', 'htf-candles', ...REST]);
        const doc = read();
        doc.charts[0].indicators.natives = [];
        storage.set('k', JSON.stringify(doc));
        await addSessionIndicators(storage, 'k');
        expect(read().charts[0].indicators.natives).toEqual([]);
    });

    it('gives a workspace that already got the first two only the rest', async () => {
        const { storage, read } = store({ ext: {}, charts: [{ id: 'c1', indicators: { manifest: ['indexlibraryy'], natives: [] } }] });
        const doc = read();
        doc.ext = { 'desktop.sessionIndicators': 1 };
        storage.set('k', JSON.stringify(doc));
        await addSessionIndicators(storage, 'k');
        expect(read().charts[0].indicators).toEqual({ manifest: [], natives: REST });
    });

    it('reaches the saved layouts too', async () => {
        const { storage, read } = store({ presets: [{ name: 'a', state: { charts: [{ id: 'c1', indicators: { manifest: ['indexlibraryy'], natives: [] } }] } }] });
        await addSessionIndicators(storage, 'k');
        expect(read().presets[0].state.charts[0].indicators.natives).toEqual(['killzones', 'htf-candles', ...REST]);
    });
});
