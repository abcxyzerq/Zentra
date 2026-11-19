// A chart's secondary series follow its market, and a market switch leaves nothing of the
// old market behind: secondary fetches carry the chart's session and degrade to an empty
// series on failure, and a load parked on an unservable symbol stops waiting once the chart
// moves on — it never reports, resumes, or re-points the default venue later.
import { describe, it, expect, vi, afterEach } from 'vitest';
import { Vela } from '../src/index';
import { MultiProviderFeed } from '../src/data/MultiProviderFeed';
import { BarStore } from '../src/data/BarStore';
import type { IChartRenderer } from '../src/core/ports/IChartRenderer';
import type { ScriptingEngine, ExecutionRequest, ExecutionSession, FetchSeries, PreparedScript } from '../src/core/ports/ScriptingEngine';
import type { DataProvider } from '../src/core/ports/DataProvider';
import type { MarketDataFeed, BarRange } from '../src/core/ports/MarketDataFeed';
import type { MarketConfig } from '../src/core/options';
import type { OHLCV } from '../src/core/model/ohlcv';

const flush = async (): Promise<void> => {
    for (let i = 0; i < 8; i += 1) await new Promise((r) => setTimeout(r, 0));
};

const charts: Vela[] = [];
afterEach(() => {
    while (charts.length) charts.pop()!.destroy();
    vi.restoreAllMocks();
});

function makeBars(n: number): OHLCV[] {
    return Array.from({ length: n }, (_, i) => ({ time: 1_700_000_000_000 + i * 3_600_000, open: 1, high: 2, low: 0, close: 1, volume: 1 }));
}

function renderer(): IChartRenderer {
    return {
        name: 'fake',
        features: [] as readonly string[],
        capabilities: {
            panes: true, paneManagement: false, fills: 'native', bgcolor: 'native', hline: 'native', markers: true,
            barcolor: 'native', perPointColor: true, drawings: true, userDrawings: false, tables: true, inputsUI: true,
        },
        applyFeature() {},
        readFeature: () => undefined,
        mount() {}, setTheme() {}, resize() {}, destroy() {},
        setBars() {}, updateBar() {}, ensurePane() {}, removePane() {},
        mountIndicator: (m: { id: string }) => ({ id: m.id }),
        updateIndicator() {}, removeIndicator() {}, setIndicatorInputs() {},
        onInputChange: () => () => {}, onRemoveIndicator: () => () => {},
        onCrosshairMove: () => () => {}, onClick: () => () => {},
        getVisibleRange: () => null, setVisibleRange() {}, onViewportChange: () => () => {},
    } as unknown as IChartRenderer;
}

function chart(market: MarketConfig, deps: { dataFeed: MarketDataFeed; engines?: ScriptingEngine[] }): Vela {
    const c = new Vela({} as unknown as HTMLElement, { live: false, volume: false, ...market }, { renderer: renderer(), engines: [], ...deps });
    charts.push(c);
    return c;
}

/** Hands the test the series gateway a run receives. */
class GatewayEngine implements ScriptingEngine {
    readonly language = 'pine';
    readonly capabilities = { streaming: false, visibleRange: false, inputs: false };
    fetch: FetchSeries | undefined;
    prepare(_source: string, instanceId: string): Promise<PreparedScript> {
        return Promise.resolve({ language: 'pine', inputs: [], meta: { title: 'Gateway', overlay: true }, reactsToViewport: false, token: { instanceId } });
    }
    execute(req: ExecutionRequest): ExecutionSession {
        this.fetch = req.fetchSeries;
        return { stop() {}, update() {}, setVisibleRange() {}, notifyBars() {} } as ExecutionSession;
    }
}

class RangeFeed implements MarketDataFeed {
    ranges: MarketConfig[] = [];
    failRanges = false;
    async load(): Promise<OHLCV[]> {
        return makeBars(50);
    }
    async loadRange(cfg: MarketConfig, _range: BarRange): Promise<OHLCV[]> {
        this.ranges.push(cfg);
        if (this.failRanges) throw new Error('network blip');
        return makeBars(5);
    }
    subscribe(): () => void {
        return () => {};
    }
}

function provider(tickers: string[]): { provider: DataProvider; fetched: string[] } {
    const fetched: string[] = [];
    return {
        fetched,
        provider: {
            getBars(ticker, _tf, range) {
                fetched.push(ticker);
                return Promise.resolve(tickers.includes(ticker) ? makeBars(range.limit ?? 10) : []);
            },
            listSymbols: () => Promise.resolve(tickers.map((ticker) => ({ ticker }))),
        },
    };
}

describe('secondary series', () => {
    it('load in the chart’s session', async () => {
        const feed = new RangeFeed();
        const engine = new GatewayEngine();
        const c = chart({ symbol: 'SYM', timeframe: '60', session: 'extended' }, { dataFeed: feed, engines: [engine] });
        c.addIndicator('gateway');
        await flush();
        await engine.fetch!('SYM', '5', { from: 0 });
        expect(feed.ranges[feed.ranges.length - 1]).toMatchObject({ symbol: 'SYM', timeframe: '5', session: 'extended' });
    });

    it('degrade to an empty series when the fetch fails', async () => {
        const warn = vi.spyOn(console, 'warn').mockImplementation(() => {});
        const feed = new RangeFeed();
        const engine = new GatewayEngine();
        const c = chart({ symbol: 'SYM', timeframe: '60' }, { dataFeed: feed, engines: [engine] });
        c.addIndicator('gateway');
        await flush();
        feed.failRanges = true;
        await expect(engine.fetch!('OTHER', '60', { from: 0 })).resolves.toEqual([]);
        expect(warn).toHaveBeenCalledWith(expect.stringContaining('network blip'));
    });
});

describe('a load parked on an unservable symbol', () => {
    it('stops waiting when its signal aborts', async () => {
        const feed = new MultiProviderFeed(new BarStore());
        const abort = new AbortController();
        const parked = feed.loadProgressive({ symbol: 'old:OLD', timeframe: '60', bars: 10 }, () => {}, { signal: abort.signal });
        abort.abort();
        await expect(parked).rejects.toBeDefined();
        const old = provider(['OLD']);
        await feed.registerProvider('old', old.provider);
        await flush();
        expect(old.fetched).toEqual([]);
    });

    it('is dropped by a market switch: it never resumes for the old symbol later', async () => {
        vi.spyOn(console, 'warn').mockImplementation(() => {});
        const feed = new MultiProviderFeed(new BarStore());
        const c = chart({ symbol: 'old:OLD', timeframe: '60' }, { dataFeed: feed });
        await flush();
        const switched = c.setMarket({ symbol: 'new:NEW' });
        await feed.registerProvider('new', provider(['NEW', 'BOTH']).provider);
        await switched;
        await feed.registerProvider('old', provider(['OLD', 'BOTH']).provider); // the old venue shows up late
        await flush();
        // A bare symbol both venues list still defaults to the venue on screen.
        expect(feed.resolveSymbol('BOTH')?.provider).toBe('new');
    });

    it('is not reported to a chart showing another symbol', async () => {
        vi.spyOn(console, 'warn').mockImplementation(() => {});
        const feed = new MultiProviderFeed(new BarStore());
        chart({ symbol: 'NOPE', timeframe: '60' }, { dataFeed: feed });
        const other = chart({ symbol: 'BTC', timeframe: '60' }, { dataFeed: feed }); // a second chart on the shared feed
        const reports: string[] = [];
        other.on('data:unresolved', (e) => reports.push(e.symbol));
        await feed.registerProvider('a', provider(['BTC']).provider);
        await flush();
        expect(reports).toEqual([]);
    });
});
