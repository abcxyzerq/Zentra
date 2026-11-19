// The bar cache answers only what it really holds: second timeframes size their fetches in
// seconds, a failed fetch is never recorded as covered, an older block fetched on its own
// never makes a later newest load read as one unbroken history, and the current symbol's
// own series survives the purge of other symbols.
import { describe, it, expect, vi, afterEach } from 'vitest';
import { MultiProviderFeed } from '../src/data/MultiProviderFeed';
import { BarStore, seriesKey } from '../src/data/BarStore';
import { timeframeToMs } from '../src/data/timeframe';
import type { DataProvider } from '../src/core/ports/DataProvider';
import type { BarRange } from '../src/core/ports/MarketDataFeed';
import type { OHLCV } from '../src/core/model/ohlcv';

afterEach(() => vi.restoreAllMocks());

/** `n` bars of `step` ms ending at the current `step` boundary. */
function timeline(n: number, step: number): { all: OHLCV[]; at: (i: number) => number } {
    const t0 = Math.floor(Date.now() / step) * step - (n - 1) * step;
    const at = (i: number): number => t0 + i * step;
    return { all: Array.from({ length: n }, (_, i) => ({ time: at(i), open: 1, high: 2, low: 0, close: 1, volume: 1 })), at };
}

/** A count/time-bounded source over `bars()`; `fail` makes every request throw. */
function source(bars: () => OHLCV[], tf?: string): { provider: DataProvider; state: { fail: boolean } } {
    const state = { fail: false };
    const provider: DataProvider = {
        async getBars(_ticker, timeframe, r: BarRange) {
            if (state.fail) throw new Error('network blip');
            if (tf && timeframe !== tf) return [];
            let out = bars().filter((b) => (r.from == null || b.time >= r.from) && (r.to == null || b.time <= r.to));
            if (r.limit != null && out.length > r.limit) out = r.from != null && r.to == null ? out.slice(0, r.limit) : out.slice(-r.limit);
            return out;
        },
    };
    return { provider, state };
}

describe('second timeframes', () => {
    it('read as seconds', () => {
        expect(timeframeToMs('1S')).toBe(1_000);
        expect(timeframeToMs('30S')).toBe(30_000);
        expect(timeframeToMs('15s')).toBe(15_000);
    });

    it('a warm reload fetches every second since the cached bars', async () => {
        const { all, at } = timeline(2000, 1_000);
        let now = 1499;
        const { provider } = source(() => all.slice(0, now + 1));
        const feed = new MultiProviderFeed(new BarStore());
        await feed.registerProvider('fake', provider);
        const cfg = { symbol: 'fake:SYM', timeframe: '1S', bars: 500 };
        await feed.load(cfg);
        now = 1999; // 500 seconds later the chart comes back to 1S
        const bars = await feed.load(cfg);
        expect(bars[bars.length - 1]!.time).toBe(at(1999));
        expect(bars).toHaveLength(500);
    });
});

describe('a failed ranged fetch', () => {
    it('leaves no hole behind a backward extension', async () => {
        const { all, at } = timeline(2000, 3_600_000);
        const { provider, state } = source(() => all);
        const feed = new MultiProviderFeed(new BarStore());
        await feed.registerProvider('fake', provider);
        const cfg = { symbol: 'fake:SYM', timeframe: '60' };
        expect((await feed.loadRange(cfg, { from: at(1000) }))[0]!.time).toBe(at(1000));

        state.fail = true;
        await expect(feed.loadRange(cfg, { from: at(500) })).rejects.toThrow('network blip');
        state.fail = false;

        expect((await feed.loadRange(cfg, { from: at(500) }))[0]!.time).toBe(at(500));
        expect(await feed.loadRange(cfg, { from: at(500), to: at(800) })).toHaveLength(301);
    });

    it('is fetched again on the next request instead of served empty from the cache', async () => {
        const { all, at } = timeline(2000, 3_600_000);
        const { provider, state } = source(() => all);
        const feed = new MultiProviderFeed(new BarStore());
        await feed.registerProvider('fake', provider);
        const cfg = { symbol: 'fake:SYM', timeframe: '60' };

        state.fail = true;
        await expect(feed.loadRange(cfg, { from: at(1500) })).rejects.toThrow('network blip');
        state.fail = false;
        expect(await feed.loadRange(cfg, { from: at(1500) })).toHaveLength(500);
    });

    it('never rejects a warm load: the cached bars still answer', async () => {
        const warn = vi.spyOn(console, 'warn').mockImplementation(() => {});
        const { all, at } = timeline(2000, 3_600_000);
        const { provider, state } = source(() => all);
        const feed = new MultiProviderFeed(new BarStore());
        await feed.registerProvider('fake', provider);
        const cfg = { symbol: 'fake:SYM', timeframe: '60', bars: 200 };
        await feed.load(cfg);

        state.fail = true;
        const bars = await feed.load(cfg);
        expect(bars).toHaveLength(199); // the closed bars; the forming one comes with the next fetch
        expect(bars[bars.length - 1]!.time).toBe(at(1998));
        expect(warn).toHaveBeenCalledWith(expect.stringContaining('data fetch failed'));
    });
});

describe('an older block cached before the newest bars', () => {
    it('does not make the stretch between them read as covered', async () => {
        const { all, at } = timeline(20_000, 300_000);
        const { provider } = source(() => all, '5');
        const feed = new MultiProviderFeed(new BarStore());
        await feed.registerProvider('fake', provider);
        await feed.load({ symbol: 'fake:SYM', timeframe: '60', bars: 500 }); // chart on 1h
        await feed.loadRange({ symbol: 'fake:SYM', timeframe: '5' }, { from: at(1000), to: at(1300) }); // a 5m window, far back
        await feed.load({ symbol: 'fake:SYM', timeframe: '5', bars: 500 }); // the chart switches to 5m
        expect(await feed.loadRange({ symbol: 'fake:SYM', timeframe: '5' }, { from: at(5000), to: at(5100) })).toHaveLength(101);
    });
});

describe('the current-symbol purge', () => {
    it('keeps the current symbol’s own series when given its canonical symbol', () => {
        const store = new BarStore();
        const bar: OHLCV = { time: 1, open: 1, high: 1, low: 1, close: 1, volume: 1 };
        store.merge(seriesKey('fake', 'SYM', '60'), [bar]);
        store.merge(seriesKey('fake', 'OTHER', '60'), [bar]);
        store.retainSymbol('fake:SYM');
        expect(store.get(seriesKey('fake', 'SYM', '60'))).toEqual([bar]);
        expect(store.get(seriesKey('fake', 'OTHER', '60'))).toBeUndefined();
    });
});
