// Live ticks on the forming bar fold into at most one re-run of a whole-history native per
// short window, with a trailing run so the last tick always lands; anything else (a new bar)
// re-runs at once.
import { describe, it, expect, afterEach } from 'vitest';
import { Vela } from '../src/index';
import type { IChartRenderer, RendererCapabilities, IndicatorRenderHandle, VisibleRange } from '../src/core/ports/IChartRenderer';
import type { MarketDataFeed } from '../src/core/ports/MarketDataFeed';
import type { MarketConfig } from '../src/core/options';
import type { OHLCV } from '../src/core/model/ohlcv';
import type { IndicatorModel } from '../src/core/model/indicator';
import type { ScenePatch } from '../src/core/model/patch';
import { isLineLikeSeries } from '../src/core/model/series';
import type { Unsubscribe } from '../src/core/util/types';
import { classicSpecs, classicDescriptor } from '../src/core/native-indicators/classics';
import { registerNativeIndicator, unregisterNativeIndicator, type NativeIndicatorDescriptor } from '../src/core/native-indicators/NativeIndicator';

const sleep = (ms: number): Promise<void> => new Promise((r) => setTimeout(r, ms));
const flush = async (): Promise<void> => {
    for (let i = 0; i < 6; i += 1) await sleep(0);
};

const HOUR = 3_600_000;
const bars: OHLCV[] = Array.from({ length: 300 }, (_, i) => {
    const close = 100 + 10 * Math.sin(i / 7);
    return { time: 1_700_000_000_000 + i * HOUR, open: close - 1, high: close + 1, low: close - 2, close, volume: 1 };
});

/** Keeps each indicator's current model the way the renderer would: mounts replace it, value patches update it. */
class RecordingRenderer implements IChartRenderer {
    readonly capabilities: RendererCapabilities = {
        panes: true, paneManagement: false, fills: 'primitive', bgcolor: 'primitive', hline: 'native',
        markers: true, barcolor: 'approximated', perPointColor: true, drawings: true, userDrawings: false, tables: true, inputsUI: true,
    };
    readonly name = 'recording';
    readonly features: readonly string[] = [];
    bars: OHLCV[] = [];
    models = new Map<string, IndicatorModel>();
    applyFeature(): void {}
    readFeature(): unknown { return undefined; }
    mount(): void {}
    setTheme(): void {}
    resize(): void {}
    destroy(): void {}
    setBars(b: OHLCV[]): void { this.bars = [...b]; }
    updateBar(bar: OHLCV): void {
        const last = this.bars[this.bars.length - 1];
        if (last && last.time === bar.time) this.bars[this.bars.length - 1] = bar;
        else this.bars.push(bar);
    }
    setNativeData(): void {}
    ensurePane(): void {}
    removePane(): void {}
    mountIndicator(model: IndicatorModel): IndicatorRenderHandle {
        this.models.set(model.id, { ...model, series: model.series.map((s) => ({ ...s })) });
        return { id: model.id };
    }
    updateIndicator(h: IndicatorRenderHandle, patch: ScenePatch): void {
        const model = this.models.get(h.id);
        if (!model || patch.kind !== 'value') return;
        for (const delta of patch.series) {
            const spec = model.series.find((s) => s.id === delta.seriesId);
            if (spec && delta.kind === 'points' && isLineLikeSeries(spec)) spec.points = delta.points;
        }
    }
    removeIndicator(h: IndicatorRenderHandle): void { this.models.delete(h.id); }
    setIndicatorInputs(): void {}
    setIndicatorVisible(): void {}
    setIndicatorStatus(): void {}
    onInputChange(): Unsubscribe { return () => {}; }
    onRemoveIndicator(): Unsubscribe { return () => {}; }
    onCrosshairMove(): Unsubscribe { return () => {}; }
    onClick(): Unsubscribe { return () => {}; }
    getVisibleRange(): VisibleRange | null { return null; }
    setVisibleRange(): void {}
    onViewportChange(): Unsubscribe { return () => {}; }
    onPriceStyleChange(): Unsubscribe { return () => {}; }
}

class LiveFeed implements MarketDataFeed {
    onBar: ((bar: OHLCV) => void) | null = null;
    load(cfg: MarketConfig): Promise<OHLCV[]> {
        return Promise.resolve(bars.slice(-(cfg.bars ?? 300)));
    }
    subscribe(_cfg: MarketConfig, onBar: (bar: OHLCV) => void): Unsubscribe {
        this.onBar = onBar;
        return () => (this.onBar = null);
    }
}

const emaSpec = classicSpecs.find((s) => s.type === 'ema')!;
const emaDefaults = Object.fromEntries(emaSpec.inputs.map((i) => [i.key, i.defval]));
const emaOver = (b: readonly OHLCV[]): readonly number[] => emaSpec.compute(b, emaDefaults).plots[0]!.values;

/** The classic EMA, counting its re-runs. */
let runs = 0;
const base = classicDescriptor(emaSpec);
const countedEma: NativeIndicatorDescriptor = {
    ...base,
    type: 'counted-ema',
    create: () => {
        const inner = base.create();
        return {
            start: (ctx, inputs) => inner.start(ctx, inputs),
            onBars: () => {
                runs += 1;
                inner.onBars();
            },
            onViewport: (r) => inner.onViewport(r),
            setInputs: (inputs) => inner.setInputs(inputs),
            suspend: () => inner.suspend(),
            resume: () => inner.resume(),
            stop: () => inner.stop(),
        };
    },
};

async function setup(): Promise<{ chart: Vela; renderer: RecordingRenderer; feed: LiveFeed; painted: () => number | null | undefined }> {
    registerNativeIndicator(countedEma);
    const feed = new LiveFeed();
    const renderer = new RecordingRenderer();
    const chart = new Vela({} as unknown as HTMLElement, { bars: 300, live: true }, { renderer, engines: [], dataFeed: feed });
    await chart.ready();
    await chart.historyComplete();
    const ema = chart.addNativeIndicator('counted-ema');
    await flush();
    runs = 0;
    const painted = (): number | null | undefined => {
        const line = renderer.models.get(ema.id)?.series.find(isLineLikeSeries);
        return line?.points[line.points.length - 1]?.value;
    };
    return { chart, renderer, feed, painted };
}

afterEach(() => unregisterNativeIndicator('counted-ema'));

describe('live ticks on a whole-history native', () => {
    it('fold a burst on the forming bar into at most two re-runs, and the last tick lands', async () => {
        const { chart, renderer, feed, painted } = await setup();
        const forming = bars[bars.length - 1]!;
        for (let i = 1; i <= 20; i++) feed.onBar!({ ...forming, close: forming.close + i / 10 });
        expect(runs).toBe(1); // the first tick of the window runs at once
        await sleep(150);
        expect(runs).toBe(2); // one trailing run for the other 19
        expect(renderer.bars[renderer.bars.length - 1]!.close).toBeCloseTo(forming.close + 2, 9);
        const truth = emaOver(renderer.bars);
        expect(painted()).toBeCloseTo(truth[truth.length - 1]!, 9);
        chart.destroy();
    });

    it('re-run at once when a new bar opens, even inside a tick window', async () => {
        const { chart, renderer, feed, painted } = await setup();
        const forming = bars[bars.length - 1]!;
        feed.onBar!({ ...forming, close: forming.close + 1 });
        feed.onBar!({ ...forming, close: forming.close + 2 }); // folded into the window
        feed.onBar!({ ...forming, time: forming.time + HOUR, close: forming.close + 3 });
        expect(runs).toBe(2);
        const truth = emaOver(renderer.bars);
        expect(painted()).toBeCloseTo(truth[truth.length - 1]!, 9); // synchronously, no wait
        await sleep(150);
        expect(runs).toBe(2); // the new bar's run covered the folded tick
        chart.destroy();
    });

    it('drop a pending trailing run when the chart is destroyed', async () => {
        const { chart, feed } = await setup();
        const forming = bars[bars.length - 1]!;
        feed.onBar!({ ...forming, close: forming.close + 1 });
        feed.onBar!({ ...forming, close: forming.close + 2 });
        chart.destroy();
        await sleep(150);
        expect(runs).toBe(1);
    });
});
