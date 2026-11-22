// Killzones: session detection in New York time (daylight saving included), the box, pivots and
// labels of each session, and the live box following every tick.
import { describe, it, expect } from 'vitest';
import type { NativeIndicatorContext, NativeIndicatorOutput, OHLCV, InputValue } from '../src/plugin';
import { zoneOffset, wallClock, parseSession, inSession } from '../desktop/indicators/shared';
import { KillzonesIndicator, killzoneInputs } from '../desktop/indicators/killzones';

const MIN = 60_000;
const ny = zoneOffset('America/New_York');
const inNy = (sess: string, t: number) => {
    const { minute, dow } = wallClock(t, ny);
    return inSession(parseSession(sess)!, minute, dow);
};

describe('killzone sessions', () => {
    it('reads New York time across both daylight-saving changes', () => {
        // 2026: daylight time from 8 March 07:00 UTC to 1 November 06:00 UTC.
        expect(inNy('0930-1100', Date.UTC(2026, 2, 6, 14, 30))).toBe(true); // Fri, EST
        expect(inNy('0930-1100', Date.UTC(2026, 2, 6, 13, 30))).toBe(false);
        expect(inNy('0930-1100', Date.UTC(2026, 2, 9, 13, 30))).toBe(true); // Mon, EDT
        expect(inNy('0930-1100', Date.UTC(2026, 2, 9, 15, 0))).toBe(false);
        expect(inNy('0930-1100', Date.UTC(2026, 9, 30, 13, 30))).toBe(true); // Fri, EDT
        expect(inNy('0930-1100', Date.UTC(2026, 10, 2, 13, 30))).toBe(false); // Mon, EST
        expect(inNy('0930-1100', Date.UTC(2026, 10, 2, 14, 30))).toBe(true);
        // The change itself: 01:59 EST is followed by 03:00 EDT.
        expect(wallClock(Date.UTC(2026, 2, 8, 6, 59), ny).minute).toBe(1 * 60 + 59);
        expect(wallClock(Date.UTC(2026, 2, 8, 7, 0), ny).minute).toBe(3 * 60);
    });

    it('runs the Asia session up to midnight', () => {
        const t = (h: number, m: number) => Date.UTC(2026, 0, 14, h + 5, m); // New York = UTC-5 in January
        expect(inNy('2000-0000', t(19, 59))).toBe(false);
        expect(inNy('2000-0000', t(20, 0))).toBe(true);
        expect(inNy('2000-0000', t(23, 59))).toBe(true);
        expect(inNy('2000-0000', t(24, 0))).toBe(false);
        // An overnight session spans midnight and counts as the day it ends on.
        expect(inNy('2200-0200:5', t(23, 0))).toBe(true); // Wed 23:00 belongs to Thursday
        expect(inNy('2200-0200:5', t(25, 0))).toBe(true); // Thu 01:00
        expect(inNy('2200-0200:5', t(-1, 0))).toBe(false); // Tue 23:00 belongs to Wednesday
    });

    it('takes a GMT choice as a fixed offset', () => {
        const gmt2 = zoneOffset('GMT+2');
        expect(wallClock(Date.UTC(2026, 6, 1, 7, 30), gmt2).minute).toBe(9 * 60 + 30);
        expect(wallClock(Date.UTC(2026, 0, 1, 7, 30), gmt2).minute).toBe(9 * 60 + 30);
        expect(wallClock(Date.UTC(2026, 0, 1, 7, 30), zoneOffset('GMT-5')).minute).toBe(2 * 60 + 30);
    });
});

/** 1-minute bars on Wednesday 14 January 2026 from `from` to `to` New York time, flat at 100. */
function day(from: number, to: number): OHLCV[] {
    const out: OHLCV[] = [];
    for (let m = from * 60; m < to * 60; m++) {
        const time = Date.UTC(2026, 0, 14, 5, 0) + m * MIN;
        out.push({ time, open: 100, high: 100.5, low: 99.5, close: 100 });
    }
    return out;
}
const at = (bars: OHLCV[], h: number, m: number) => bars.findIndex((b) => b.time === Date.UTC(2026, 0, 14, 5 + h, m));

function harness(bars: OHLCV[], inputs: Record<string, InputValue> = {}, live = true) {
    const outs: NativeIndicatorOutput[] = [];
    const alerts: string[] = [];
    const ctx = { id: 'kz', symbol: 'EURUSD', timeframe: '1', live, bars: () => bars, data: {} as never, emit: (o: NativeIndicatorOutput) => outs.push(o), pushData() {}, setStatus() {} } as NativeIndicatorContext;
    const kz = new KillzonesIndicator((t) => alerts.push(t));
    kz.start(ctx, { use_asia: false, use_nyam: false, use_nylu: false, use_nypm: false, ...inputs });
    return { kz, outs, alerts, last: () => outs[outs.length - 1]! };
}

const london = (o: NativeIndicatorOutput) => o.boxes!.filter((b) => b.text === 'London');

describe('killzone drawings', () => {
    it('boxes the session from its first bar to its last, high to low', () => {
        const bars = day(1, 7);
        bars[at(bars, 3, 10)]!.high = 103;
        bars[at(bars, 4, 30)]!.low = 98;
        const { last } = harness(bars);
        const [box] = london(last());
        expect(box).toMatchObject({ left: Date.UTC(2026, 0, 14, 7, 0), right: Date.UTC(2026, 0, 14, 9, 59), top: 103, bottom: 98, xloc: 'bar_time' });
        expect(box!.bgColor).toBe('rgba(242,54,69,0.3)');
        const tags = last().labels!;
        expect(tags.find((l) => l.text === 'LO.H')).toMatchObject({ x: Date.UTC(2026, 0, 14, 8, 10), y: 103, style: 'label_down' });
        expect(tags.find((l) => l.text === 'LO.L')).toMatchObject({ x: Date.UTC(2026, 0, 14, 9, 30), y: 98, style: 'label_up' });
    });

    it('extends a pivot until price trades through it, then stops it there', () => {
        const bars = day(1, 8);
        bars[at(bars, 3, 0)]!.high = 103;
        bars[at(bars, 6, 15)]!.high = 103.5; // breaks the London high after the session
        const hi = (o: NativeIndicatorOutput) => o.lines!.find((l) => l.id.endsWith('.hi'))!;
        let h = harness(bars);
        expect(hi(h.last())).toMatchObject({ x1: Date.UTC(2026, 0, 14, 8, 0), x2: Date.UTC(2026, 0, 14, 11, 15), y1: 103 });
        h = harness(bars, { ext_pivots: 'Past Mitigation' });
        expect(hi(h.last()).x2).toBe(bars[bars.length - 1]!.time);
        h = harness(day(1, 8), { show_pivots: false });
        expect(h.last().lines).toEqual([]);
        expect(h.last().labels).toEqual([]);
    });

    it('moves right-side labels with price and turns them on a break', () => {
        const bars = day(1, 8);
        bars[at(bars, 3, 0)]!.high = 103;
        bars[at(bars, 6, 15)]!.high = 103.5;
        const tag = (o: NativeIndicatorOutput) => o.labels!.find((l) => l.text === 'LO.H (103)')!;
        const { last } = harness(bars, { label_right: true, label_price: true });
        expect(tag(last())).toMatchObject({ x: Date.UTC(2026, 0, 14, 11, 15), style: 'label_down' });
    });

    it('keeps only the session drawing limit of boxes', () => {
        const bars: OHLCV[] = [];
        for (let d = 0; d < 5; d++) for (let m = 0; m < 24 * 60; m += 15) bars.push({ time: Date.UTC(2026, 0, 12 + d, 5, 0) + m * MIN, open: 1, high: 2, low: 0, close: 1 });
        const h = harness(bars, { max_days: 3 });
        expect(london(h.last())).toHaveLength(3);
        expect(london(harness(bars).last())).toHaveLength(5);
    });

    it('shows the range table with the average of past sessions', () => {
        const bars = day(1, 7);
        bars[at(bars, 3, 0)]!.high = 102;
        const t = harness(bars, { show_range: true }).last().tables![0]!;
        expect(t.cells.map((r) => r.map((c) => c?.text))).toEqual([
            ['Killzone', 'Range', 'Avg (1)'],
            ['London', '2.5', '2.5'],
        ]);
    });

    it('draws nothing above the timeframe limit', () => {
        const outs: NativeIndicatorOutput[] = [];
        const ctx = { id: 'kz', symbol: 'X', timeframe: '60', live: false, bars: () => day(1, 7), data: {} as never, emit: (o: NativeIndicatorOutput) => outs.push(o), pushData() {}, setStatus() {} } as NativeIndicatorContext;
        new KillzonesIndicator().start(ctx, {});
        expect(outs[0]!.boxes).toEqual([]);
    });
});

describe('killzones in real time', () => {
    it('moves the live box on a tick and rolls the tick back when the next one undoes it', () => {
        const bars = day(1, 4); // the forming bar is 03:59, inside London
        const h = harness(bars);
        expect(london(h.last())[0]!.top).toBe(100.5);
        const i = bars.length - 1;
        bars[i] = { ...bars[i]!, high: 101.7, close: 101.6 };
        h.kz.onBars();
        expect(london(h.last())[0]!.top).toBe(101.7);
        expect(h.last().labels!.find((l) => l.text === 'LO.H')).toMatchObject({ x: bars[i]!.time, y: 101.7 });
        // A tick never leaves anything behind: the forming bar is replayed over the closed state.
        bars[i] = { ...bars[i]!, high: 100.9 };
        h.kz.onBars();
        expect(london(h.last())[0]!.top).toBe(100.9);
        // The bar closes and the next one opens: the high it closed with stays.
        bars.push({ time: bars[i]!.time + MIN, open: 100, high: 100.2, low: 99.9, close: 100 });
        h.kz.onBars();
        expect(london(h.last())[0]!.top).toBe(100.9);
    });

    it('alerts once when a live tick breaks the latest session high', () => {
        const bars = day(1, 7);
        const h = harness(bars);
        expect(h.alerts).toEqual([]); // history never alerts
        const i = bars.length - 1;
        bars[i] = { ...bars[i]!, high: 101 };
        h.kz.onBars();
        h.kz.onBars();
        bars.push({ time: bars[i]!.time + MIN, open: 100, high: 101.2, low: 100, close: 101 });
        h.kz.onBars();
        expect(h.alerts).toEqual(['EURUSD: Broke London High']);
        // A replay is history too.
        const past = day(1, 7);
        const replay = harness(past, {}, false);
        past[past.length - 1] = { ...past[past.length - 1]!, high: 101 };
        replay.kz.onBars();
        expect(replay.alerts).toEqual([]);
    });

    it('folds the history again when older bars land in front', () => {
        const bars = day(3, 7);
        const h = harness(bars);
        expect(london(h.last())[0]!.left).toBe(Date.UTC(2026, 0, 14, 8, 0));
        bars.unshift(...day(1, 3));
        h.kz.onBars();
        expect(london(h.last())[0]!.left).toBe(Date.UTC(2026, 0, 14, 7, 0));
    });
});

describe('killzone inputs', () => {
    it('keeps every input of the script section', () => {
        expect(killzoneInputs().map((i) => i.key)).toEqual([
            'max_days', 'tf_limit', 'gmt_tz', 'lbl_size', 'txt_color', 'use_cutoff', 'cutoff',
            'show_kz', 'show_kz_text',
            'use_asia', 'as_txt', 'asia', 'as_color',
            'use_london', 'lo_txt', 'london', 'lo_color',
            'use_nyam', 'na_txt', 'nyam', 'na_color',
            'use_nylu', 'nl_txt', 'nylu', 'nl_color',
            'use_nypm', 'np_txt', 'nypm', 'np_color',
            'box_transparency', 'text_transparency',
            'show_pivots', 'use_alerts', 'show_midpoints', 'stop_midpoints', 'show_labels', 'label_price', 'label_right', 'ext_pivots', 'ext_which',
            'ash_str', 'asl_str', 'loh_str', 'lol_str', 'nah_str', 'nal_str', 'nlh_str', 'nll_str', 'nph_str', 'npl_str',
            'kzp_style', 'kzp_width', 'kzm_style', 'kzm_width',
            'show_range', 'show_range_avg', 'range_avg', 'range_pos', 'range_size',
        ]);
        expect(killzoneInputs().find((i) => i.key === 'gmt_tz')!.options).toHaveLength(28);
    });
});
