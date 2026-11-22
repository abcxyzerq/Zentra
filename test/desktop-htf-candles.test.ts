// Higher-timeframe candles: built from the source's own higher-timeframe bars, the forming one
// following the chart's ticks, drawn right of the last bar, with a countdown to each close.
import { describe, it, expect, afterEach, vi } from 'vitest';
import type { NativeIndicatorContext, NativeIndicatorOutput, OHLCV, InputValue, BarRange } from '../src/plugin';
import { HtfCandlesIndicator, htfInputs, countdownText, nextClose } from '../desktop/indicators/htf-candles';

const MIN = 60_000;
const flush = async () => {
    for (let i = 0; i < 10; i++) await Promise.resolve();
};

/** Daily bars from 1 to 15 January 2026; the 15th is still forming. */
const daily = (): OHLCV[] =>
    Array.from({ length: 15 }, (_, k) => ({ time: Date.UTC(2026, 0, 1 + k), open: 100 + k, high: 101 + k, low: 99 + k, close: 100.5 + k }));
/** 1-minute chart bars from 14 January 00:00 to 15 January 11:59 UTC, around 114. */
const minutes = (): OHLCV[] =>
    Array.from({ length: 36 * 60 }, (_, i) => ({ time: Date.UTC(2026, 0, 14) + i * MIN, open: 114, high: 114.6, low: 113.8, close: 114.2 }));

const ONLY_DAILY = { htf1_show: false, htf2_show: false, htf3_show: false, htf4_show: false, htf6_show: false };

function harness(bars: OHLCV[], series: Record<string, OHLCV[]>, inputs: Record<string, InputValue> = {}, { live = true, timeframe = '1' } = {}) {
    const outs: NativeIndicatorOutput[] = [];
    const calls: Array<{ tf: string; range: BarRange }> = [];
    const provider = {
        getBars: async (_ticker: string, tf: string, range: BarRange) => {
            calls.push({ tf, range });
            return (series[tf] ?? []).slice(-(range.limit ?? 1e9));
        },
    };
    const data = { resolve: () => ({ provider: 'fake', ticker: 'EURUSD' }), providerInstance: () => provider };
    const ctx = { id: 'htf', symbol: 'EURUSD', timeframe, live, bars: () => bars, data: data as never, emit: (o: NativeIndicatorOutput) => outs.push(o), pushData() {}, setStatus() {} } as NativeIndicatorContext;
    const htf = new HtfCandlesIndicator();
    htf.start(ctx, { ...ONLY_DAILY, ...inputs });
    return { htf, outs, calls, last: () => outs[outs.length - 1]! };
}

const bodies = (o: NativeIndicatorOutput) => o.boxes!.filter((b) => b.id.includes('.body'));
const wickTop = (o: NativeIndicatorOutput, id: string) => o.lines!.find((l) => l.id === id)!;

afterEach(() => {
    vi.useRealTimers();
});

describe('higher-timeframe candles', () => {
    it('shows the full candle count from the source, newest right of the last bar', async () => {
        const bars = minutes();
        const h = harness(bars, { D: daily() });
        await flush();
        const b = bodies(h.last());
        expect(b).toHaveLength(10);
        const base = bars.length - 1;
        // Oldest at the padding, each next one width 2 + space 1 further right.
        expect(b.map((x) => x.left)).toEqual(Array.from({ length: 10 }, (_, i) => base + 10 + 3 * (9 - i)));
        expect(b[0]).toMatchObject({ xloc: 'bar_index', right: base + 39, top: 114.2, bottom: 114 });
        expect(b[9]).toMatchObject({ top: 105.5, bottom: 105 }); // 6 January
        expect(h.calls[0]).toMatchObject({ tf: 'D', range: { limit: 12 } });
    });

    it('moves the forming candle with every chart tick', async () => {
        const bars = minutes();
        const h = harness(bars, { D: daily() });
        await flush();
        expect(wickTop(h.last(), 'htf5.0.wickUp')).toMatchObject({ y1: 115, x1: bars.length - 1 + 38 }); // the source's 115 beats the chart's 114.6
        const i = bars.length - 1;
        bars[i] = { ...bars[i]!, high: 116.25, close: 116 };
        h.htf.onBars();
        expect(wickTop(h.last(), 'htf5.0.wickUp').y1).toBe(116.25);
        expect(bodies(h.last())[0]).toMatchObject({ top: 116, bottom: 114 });
    });

    it('labels each set with its timeframe and a countdown that ticks every second', async () => {
        vi.useFakeTimers({ toFake: ['Date', 'setTimeout', 'clearTimeout'] });
        vi.setSystemTime(Date.UTC(2026, 0, 15, 12, 0, 30));
        const bars = minutes();
        const h = harness(bars, { D: daily() });
        await flush();
        const texts = () => h.last().labels!.map((l) => l.text);
        expect(texts()).toEqual(['1D\n', '(11:59:30)', '\n1D', '(11:59:30)']);
        const name = h.last().labels![0]!;
        expect(name).toMatchObject({ x: bars.length - 1 + 10 + 13.5, y: 115, style: 'label_down', size: 'large' });
        expect(h.last().labels![2]).toMatchObject({ y: 99 + 5, style: 'label_up' });
        vi.advanceTimersByTime(1010);
        expect(texts()[1]).toBe('(11:59:29)');
        h.htf.stop();
        const count = h.outs.length;
        vi.advanceTimersByTime(5000);
        expect(h.outs.length).toBe(count);
    });

    it('places each next timeframe after the previous set', async () => {
        const bars = minutes();
        const h4: OHLCV[] = Array.from({ length: 20 }, (_, k) => ({ time: Date.UTC(2026, 0, 12) + k * 4 * 3600_000, open: 1, high: 2, low: 0, close: 1.5 }));
        const h = harness(bars, { D: daily(), '240': h4 }, { htf4_show: true });
        await flush();
        const lefts = bodies(h.last()).map((b) => b.left);
        const base = bars.length - 1;
        expect(Math.min(...lefts)).toBe(base + 10);
        // The daily set starts after ten 4-hour candles (10×2 + 9×1) and the 10-bar gap.
        expect(bodies(h.last()).filter((b) => b.id.startsWith('htf5.')).map((b) => b.left).sort((a, b) => a - b)[0]).toBe(base + 10 + 29 + 10);
    });

    it('draws only timeframes above the chart one', async () => {
        const bars = minutes();
        const series = { '5': daily(), '15': daily(), '60': daily() };
        const three = { htf1_show: true, htf2_show: true, htf3_show: true, htf5_show: false };
        const on1 = harness(bars, series, three);
        await flush();
        expect(on1.calls.map((c) => c.tf)).toEqual(['5', '15', '60']);
        const on15 = harness(bars.filter((_, i) => i % 15 === 0), series, three, { timeframe: '15' });
        await flush();
        expect(on15.calls.map((c) => c.tf)).toEqual(['60']);
        expect(new Set(bodies(on15.last()).map((b) => b.id.split('.')[0]))).toEqual(new Set(['htf3']));
    });

    it('marks a fair value gap between candles', async () => {
        const d = daily().map((b) => ({ ...b, open: 100, high: 101, low: 99, close: 100.5 }));
        d[12] = { ...d[12]!, open: 104, high: 106, low: 103, close: 105 }; // 13 January gaps above the 11th's high of 101
        const h = harness(minutes(), { D: d }, { vi_show: false });
        await flush();
        const gaps = h.last().boxes!.filter((b) => b.id.includes('.fvg'));
        expect(gaps).toHaveLength(1);
        expect(gaps[0]).toMatchObject({ top: 103, bottom: 101, bgColor: 'rgba(120,123,134,0.2)' });
        const all = h.last().boxes!;
        expect(all.indexOf(gaps[0]!)).toBeLessThan(all.findIndex((b) => b.id.includes('.body'))); // under the bodies
    });

    it('keeps a replay to the bars it has shown', async () => {
        const bars = minutes();
        const d = daily();
        d[14] = { ...d[14]!, high: 130, low: 90, close: 125 }; // the whole of the 15th, later than the replay
        d.push({ time: Date.UTC(2026, 0, 16), open: 125, high: 126, low: 124, close: 125 });
        const h = harness(bars, { D: d }, {}, { live: false });
        await flush();
        expect(h.calls[0]!.range.to).toBe(bars[bars.length - 1]!.time);
        const forming = bodies(h.last())[0]!;
        expect(forming).toMatchObject({ top: 114.2, bottom: 114 }); // open from the source, close from the chart
        expect(wickTop(h.last(), 'htf5.0.wickUp').y1).toBe(114.6);
        expect(wickTop(h.last(), 'htf5.0.wickDown').y2).toBe(113.8);
        // Counted from the replayed time, with no timer running.
        expect(h.last().labels![1]!.text).toBe('(12:00:00)');
    });

    it('opens daily candles at 8:30 New York when asked', async () => {
        // 30-minute bars from 12 January 00:00 to 15 January 11:30 UTC (New York = UTC-5).
        const halfHours: OHLCV[] = Array.from({ length: 3 * 48 + 24 }, (_, k) => ({ time: Date.UTC(2026, 0, 12) + k * 30 * MIN, open: k, high: k + 0.5, low: k - 0.5, close: k + 0.25 }));
        const bars = minutes();
        const h = harness(bars, { '30': halfHours }, { use_custom_daily: true, custom_daily: '8:30' });
        await flush();
        expect(h.calls[0]!.tf).toBe('30');
        const b = bodies(h.last());
        // Anchors at 13:30 UTC: 11 January (the bars before 12 January's), 12, 13, and the forming 14th.
        expect(b).toHaveLength(4);
        const k = (Date.UTC(2026, 0, 13, 13, 30) - Date.UTC(2026, 0, 12)) / (30 * MIN);
        expect(b[1]).toMatchObject({ bottom: k, top: k + 47 + 0.25 }); // open of 13 Jan 08:30, close of the bar before 14 Jan 08:30
    });
});

describe('countdown', () => {
    it('writes the remaining time the way the script did', () => {
        expect(countdownText(5_000)).toBe('05');
        expect(countdownText(65_000)).toBe('01:05');
        expect(countdownText(3_665_000)).toBe('01:01:05');
        expect(countdownText(90_061_000)).toBe('1D 01:01:01');
        expect(countdownText(3_600_000)).toBe('01:00:00');
    });

    it('rolls a past close forward by whole periods', () => {
        const start = Date.UTC(2026, 0, 9); // a Friday candle, looked at on Sunday
        expect(nextClose(start, 'D', Date.UTC(2026, 0, 11, 15))).toBe(Date.UTC(2026, 0, 12));
        expect(nextClose(start, 'D', Date.UTC(2026, 0, 9, 15))).toBe(Date.UTC(2026, 0, 10));
        expect(nextClose(Date.UTC(2026, 0, 1), 'M', Date.UTC(2026, 0, 20))).toBe(Date.UTC(2026, 1, 1));
        expect(nextClose(Date.UTC(2026, 0, 12, 13), '60', Date.UTC(2026, 0, 12, 13, 59, 59))).toBe(Date.UTC(2026, 0, 12, 14));
    });
});

describe('higher-timeframe inputs', () => {
    it('keeps every input of the script section', () => {
        const slots = [1, 2, 3, 4, 5, 6].flatMap((n) => [`htf${n}_show`, `htf_${n}`, `htf${n}_max`]);
        expect(htfInputs().map((i) => i.key)).toEqual([
            ...slots,
            'max_sets', 'use_custom_daily', 'custom_daily',
            'bull_body', 'bear_body', 'bull_border', 'bear_border', 'bull_wick', 'bear_wick',
            'offset', 'buffer', 'htf_buffer', 'width',
            'htf_label_show', 'htf_label_color', 'htf_label_size', 'label_position', 'label_alignment',
            'htf_timer_show', 'htf_timer_color', 'htf_timer_size',
            'daily_name', 'dow_color', 'dow_size',
            'fvg_show', 'fvg_color', 'vi_show', 'vi_color',
            'trace_show',
            'trace_o_color', 'trace_o_style', 'trace_o_size',
            'trace_c_color', 'trace_c_style', 'trace_c_size',
            'trace_h_color', 'trace_h_style', 'trace_h_size',
            'trace_l_color', 'trace_l_style', 'trace_l_size',
            'trace_anchor',
            'label_show', 'label_color', 'label_size',
        ]);
        expect(htfInputs().filter((i) => /^htf_[1-6]$/.test(i.key)).map((i) => i.defval)).toEqual(['5', '15', '60', '240', 'D', 'W']);
    });
});
