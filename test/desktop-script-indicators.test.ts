// The session levels, the CISD and the opening gaps: the rest of the session script, computed natively.
import { describe, it, expect } from 'vitest';
import type { NativeIndicator, NativeIndicatorContext, NativeIndicatorOutput, OHLCV, InputValue } from '../src/plugin';
import { SessionLevelsIndicator, periodKey } from '../desktop/indicators/session-levels';
import { CisdIndicator } from '../desktop/indicators/cisd';
import { OpeningGapsIndicator, weekGaps, dayGaps, rthGaps, holdsRthEdges, renderGaps, gapSettings, labelSpacing } from '../desktop/indicators/opening-gaps';

const MIN = 60_000;
const HOUR = 3_600_000;
const utc = (d: number, h: number, m = 0) => Date.UTC(2026, 0, d, h, m);

/** Flat bars of `step` ms from `from` to `to` (exclusive), around 100. */
function bars(from: number, to: number, step: number): OHLCV[] {
    const out: OHLCV[] = [];
    for (let t = from; t < to; t += step) out.push({ time: t, open: 100, high: 100.5, low: 99.5, close: 100 });
    return out;
}

function harness(make: (alert: (t: string) => void) => NativeIndicator, list: OHLCV[], timeframe: string, inputs: Record<string, InputValue> = {}, data: unknown = {}) {
    const outs: NativeIndicatorOutput[] = [];
    const alerts: string[] = [];
    const ctx = { id: 'x', symbol: 'EURUSD', timeframe, live: true, bars: () => list, data, emit: (o: NativeIndicatorOutput) => outs.push(o), pushData() {}, setStatus() {} } as unknown as NativeIndicatorContext;
    const ind = make((t) => alerts.push(t));
    ind.start(ctx, inputs);
    return { ind, alerts, last: () => outs[outs.length - 1]! };
}

describe('session levels', () => {
    it('counts days, Monday weeks and months in UTC', () => {
        expect(periodKey('D', utc(12, 0))).not.toBe(periodKey('D', utc(11, 23, 59)));
        expect(periodKey('W', utc(11, 23))).not.toBe(periodKey('W', utc(12, 0))); // Sunday, then Monday
        expect(periodKey('W', utc(12, 0))).toBe(periodKey('W', utc(18, 23))); // Monday to Sunday
        expect(periodKey('M', Date.UTC(2026, 0, 31, 23))).not.toBe(periodKey('M', Date.UTC(2026, 1, 1)));
    });

    it("draws each day's open and the previous day's high and low", () => {
        const list = bars(utc(12, 0), utc(15, 12), 15 * MIN);
        list.find((b) => b.time === utc(13, 9))!.high = 105;
        list.find((b) => b.time === utc(13, 15))!.low = 95;
        Object.assign(list.find((b) => b.time === utc(14, 0))!, { open: 101 });
        const { last } = harness((a) => new SessionLevelsIndicator(a), list, '15', { show_d_open: true, dhl: true, dow_labels: false });
        const out = last();
        const tag = (text: string) => out.labels!.filter((l) => l.text === text);
        // Newest first: 15, 14 and 13 January.
        expect(tag('D OPEN').map((l) => l.y)).toEqual([100, 101, 100]);
        const pdh = out.lines!.find((l) => l.id === `D.high.${utc(14, 0)}`)!;
        expect(pdh).toMatchObject({ x1: utc(14, 0), x2: utc(15, 0), y1: 105, y2: 105 });
        const pdl = out.lines!.find((l) => l.id === `D.low.${utc(14, 0)}`)!;
        expect(pdl.y1).toBe(95);
        // The newest levels run on to the bar in front.
        expect(out.lines!.find((l) => l.id === `D.high.${utc(15, 0)}`)!.x2).toBe(list[list.length - 1]!.time);
        // The first day's high is not known in full, so the second day has no PDH.
        expect(tag('PDH')).toHaveLength(2);
    });

    it('alerts once when a live bar trades through the previous high', () => {
        const list = bars(utc(12, 0), utc(14, 2), HOUR);
        const h = harness((a) => new SessionLevelsIndicator(a), list, '60', { dhl: true, alert_HL: true, tf_limit: '60' });
        list.push({ time: utc(14, 2), open: 100, high: 101, low: 99.9, close: 100.8 });
        h.ind.onBars();
        h.ind.onBars();
        list.push({ time: utc(14, 3), open: 100, high: 101.2, low: 99.9, close: 100.8 });
        h.ind.onBars();
        expect(h.alerts).toEqual(['EURUSD: Hit PDH']);
    });

    it('labels each weekday at its first bar and leaves the weekend out', () => {
        const list = bars(utc(9, 12), utc(13, 12), HOUR); // Friday noon to Tuesday noon
        const { last } = harness((a) => new SessionLevelsIndicator(a), list, '60', { gmt_tz: 'GMT+0' });
        const days = last().labels!.filter((l) => l.id.startsWith('dow.'));
        expect(days.map((l) => [l.x, l.text, l.yloc])).toEqual([
            [utc(12, 0), 'MONDAY', 'bottom'],
            [utc(13, 0), 'TUESDAY', 'bottom'],
        ]);
        const shown = harness((a) => new SessionLevelsIndicator(a), list, '60', { gmt_tz: 'GMT+0', dow_hide_wknd: false, dow_xloc: 'Midday', dow_yloc: 'Top' });
        expect(shown.last().labels!.map((l) => [l.x, l.text, l.yloc])).toEqual([
            [utc(10, 12), 'SATURDAY', 'top'],
            [utc(11, 12), 'SUNDAY', 'top'],
            [utc(12, 12), 'MONDAY', 'top'],
        ]); // Tuesday noon is past the last bar
    });

    it('draws an opening price line from its time until the cutoff, and nothing above the timeframe limit', () => {
        const list = bars(utc(14, 0), utc(14, 20), HOUR);
        list[6]!.open = 102; // 06:00
        const inputs = { gmt_tz: 'GMT+0', dow_labels: false, use_h2: true, use_cutoff: true, cutoff: '1000-1001' };
        const { last } = harness((a) => new SessionLevelsIndicator(a), list, '60', { ...inputs, tf_limit: '60' });
        const line = last().lines!.find((l) => l.id.startsWith('h0.'))!;
        expect(line).toMatchObject({ x1: utc(14, 6), x2: utc(14, 10), y1: 102 });
        expect(last().labels!.find((l) => l.text === '06:00')!.x).toBe(utc(14, 10));
        const limited = harness((a) => new SessionLevelsIndicator(a), list, '60', inputs);
        expect(limited.last().lines).toEqual([]);
    });
});

describe('CISD', () => {
    // A rally, a two-bar pullback, a new high, then a close back under the pullback's last open.
    const rally = (): OHLCV[] =>
        [
            [10, 11, 9, 10.5],
            [10.5, 12, 10, 11.5],
            [11.5, 11.6, 10.8, 11],
            [11, 11.2, 10.2, 10.4],
            [10.4, 12.5, 10.3, 12.4],
        ].map(([open, high, low, close], i) => ({ time: utc(14, i), open: open!, high: high!, low: low!, close: close! }));

    it('marks the open of the pullback that a new high broke away from', () => {
        const { last } = harness((a) => new CisdIndicator(a), rally(), '60');
        const level = last().lines!.find((l) => l.id.startsWith('down.'))!;
        expect(level).toMatchObject({ xloc: 'bar_index', x1: 4, x2: 9, y1: 10.4 });
        expect(last().labels!.find((l) => l.id === `${level.id}.tag`)).toMatchObject({ text: '-CISD', x: 9, italic: true });
    });

    it('forms a bearish CISD on a close below it, alerting when asked', () => {
        const list = rally();
        const h = harness((a) => new CisdIndicator(a), list, '60', { bearishAlerts: true, showTable: true });
        list.push({ time: utc(14, 5), open: 12.4, high: 12.5, low: 10, close: 10.2 });
        h.ind.onBars();
        expect(h.alerts).toEqual(['EURUSD: Bearish CISD Formed']);
        const out = h.last();
        expect(out.lines!.find((l) => l.id.startsWith('down.'))!.x2).toBe(9); // stopped where it formed
        expect(out.labels!.some((l) => l.text === '+CISD' && l.y === 12.4)).toBe(true);
        expect(out.tables![0]!.cells[2]![0]!.text).toBe('Bearish');
        const quiet = harness((a) => new CisdIndicator(a), rally(), '60');
        list.length = 5;
        quiet.ind.onBars();
        expect(quiet.alerts).toEqual([]);
    });
});

describe('opening gaps', () => {
    // Friday 9 January to Monday 12 January 2026, hourly, with the weekend closed.
    const week = (): OHLCV[] => {
        const list = bars(utc(9, 18), utc(9, 22), HOUR).concat(bars(utc(11, 22), utc(12, 3), HOUR));
        list.find((b) => b.time === utc(11, 22))!.open = 101;
        list.find((b) => b.time === utc(12, 0))!.open = 99;
        return list;
    };

    it('finds the week gap on the first Sunday bar and the day gaps at each UTC day', () => {
        const [nwog] = weekGaps(week(), 5);
        expect(nwog).toMatchObject({ name: 'NWOG', open: 101, close: 100, openTime: utc(9, 21), date: '11 Jan 2026' });
        const ndog = dayGaps(week(), 5);
        expect(ndog.map((g) => [g.openTime, g.open, g.sunday])).toEqual([
            [utc(11, 23), 99, false], // a gap's lines start at the bar before it
            [utc(9, 21), 101, true],
        ]);
        expect(dayGaps(week(), 1)).toHaveLength(1);
    });

    it("takes the regular session's gap from the 16:14 close to the 18:00 open in New York", () => {
        const list = bars(utc(14, 20), utc(15, 0), 15 * MIN); // New York is UTC-5 in January
        list.find((b) => b.time === utc(14, 21))!.close = 99; // the 16:00 bar closes the 16:14 minute
        list.find((b) => b.time === utc(14, 23))!.open = 101; // 18:00
        const [gap] = rthGaps(list, 15 * MIN, 5);
        expect(gap).toMatchObject({ name: 'NDOG RTH', open: 101, close: 99, openTime: utc(14, 23), date: '14 Jan 2026' });
        expect([MIN, 15 * MIN, 15_000].every(holdsRthEdges)).toBe(true);
        expect([30 * MIN, 7 * MIN, HOUR].some(holdsRthEdges)).toBe(false);
    });

    it('draws only the nearest gaps above and below when asked, with the event horizon between them', () => {
        const s = gapSettings({ i_NWOG_settings_extend: 'Above and below only', ndog_show: false, ndogrth_show: false }, '60');
        const gap = (open: number, close: number, openTime: number) => ({ name: 'NWOG', date: 'd', open, close, openTime, sunday: true });
        const gaps = { NWOG: [gap(110, 108, 3), gap(104, 103, 2), gap(96, 97, 1)], NDOG: [], NDOGrth: [] };
        const last = { time: 10 * HOUR, open: 100, high: 100.5, low: 99.5, close: 100 };
        const out = renderGaps({ gaps, last, dt: HOUR, near: NaN, spacing: 0 }, s);
        expect(out.lines!.filter((l) => l.id.endsWith('.top')).map((l) => l.y1)).toEqual([104, 97]);
        expect(out.lines!.find((l) => l.id === 'NWOG.eh')).toMatchObject({ x1: 2, y1: 100, x2: 21 * HOUR });
        expect(out.linefills).toHaveLength(2);
        expect(out.labels!.map((l) => l.text)).toEqual(['NWOG high - d', 'NWOG low - d', 'NWOG high - d', 'NWOG low - d']);
    });

    it("hides a Sunday's day gap behind the week gap", () => {
        const s = gapSettings({}, '60');
        const g = { name: 'NDOG ETH', date: 'd', open: 101, close: 100, openTime: 1, sunday: true };
        const last = { time: 10 * HOUR, open: 100, high: 100.5, low: 99.5, close: 100 };
        expect(renderGaps({ gaps: { NWOG: [], NDOG: [g], NDOGrth: [] }, last, dt: HOUR, near: NaN, spacing: NaN }, s).lines).toEqual([]);
        const alone = gapSettings({ nwog_show: false }, '60');
        expect(renderGaps({ gaps: { NWOG: [], NDOG: [g], NDOGrth: [] }, last, dt: HOUR, near: NaN, spacing: NaN }, alone).labels!.map((l) => l.text)).toEqual(['NDOG ETH - d']);
    });

    it('needs about a thousand bars before it splits a gap label in two', () => {
        expect(labelSpacing(bars(0, 998 * MIN, MIN))).toBeNaN();
        expect(labelSpacing(bars(0, 999 * MIN, MIN))).toBeCloseTo(0.5);
    });

    it('fetches 15-minute bars for the regular session gap on an hourly chart', async () => {
        const quarters = bars(utc(14, 20), utc(15, 0), 15 * MIN);
        quarters.find((b) => b.time === utc(14, 21))!.close = 99;
        quarters.find((b) => b.time === utc(14, 23))!.open = 101;
        const asked: string[] = [];
        const data = {
            resolve: () => ({ provider: 'mt5', ticker: 'EURUSD' }),
            providerInstance: () => ({ getBars: async (_t: string, tf: string) => (asked.push(tf), quarters) }),
        };
        const list = bars(utc(14, 20), utc(15, 2), HOUR);
        const h = harness(() => new OpeningGapsIndicator(), list, '60', { nwog_show: false, ndog_show: false }, data);
        await new Promise((r) => setTimeout(r, 0));
        expect(asked).toEqual(['15']);
        expect(h.last().lines!.find((l) => l.id === `NDOGrth.${utc(14, 23)}.top`)!.y1).toBe(101);
        h.ind.onBars();
        expect(asked).toEqual(['15']);
    });
});
