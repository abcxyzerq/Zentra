// This Source Code Form is subject to the terms of the Mozilla Public License, v. 2.0.
// If a copy of the MPL was not distributed with this file, You can obtain one at https://mozilla.org/MPL/2.0/.
// Ported from the higher-timeframe candles of "indexlibraryy" (© tradeforopp), a section © fadizeidan.
import {
    msg,
    type NativeIndicator,
    type NativeIndicatorContext,
    type NativeIndicatorDescriptor,
    type NativeIndicatorOutput,
    type InputValue,
    type OHLCV,
    type BarRange,
    type DrawingBox,
    type DrawingLine,
    type DrawingLabel,
    type LabelStyle,
    type LineStyle,
    type BoxTextSize,
} from '../../src/plugin';
import { timeframeToMs } from '../../src/data/timeframe';
import { SecondClock } from '../../src/core/util/wall-clock';
import { num, str, bool } from '../../src/core/native-indicators/classics/define';
import type { LocalizableInput } from '../../src/core/native-indicators/localize';
import { COLOR, LINE_STYLE, fade, schema, defaults, textSize, priceText, zoneOffset, wallClock, normalizeTimeframe, timeframeSeconds } from './shared';

export const HTF_CANDLES_TYPE = 'htf-candles';

const MINUTE = 60_000;
const HOUR = 3_600_000;
const DAY = 86_400_000;

const G = { style: 'Styling', label: 'Label Settings', imbalance: 'Imbalance', trace: 'Trace' } as const;
const GROUPS = {
    [G.style]: msg('desktop.htfCandles.group.style', 'Styling'),
    [G.label]: msg('desktop.htfCandles.group.label', 'Label Settings'),
    [G.imbalance]: msg('desktop.htfCandles.group.imbalance', 'Imbalance'),
    [G.trace]: msg('desktop.htfCandles.group.trace', 'Trace'),
};
const SIZES = ['tiny', 'small', 'normal', 'large', 'huge'];
const TRACE_STYLES = ['⎯⎯⎯', '----', '····'];
const SLOT_TITLES = [
    msg('desktop.htfCandles.htf1', 'HTF 1'),
    msg('desktop.htfCandles.htf2', 'HTF 2'),
    msg('desktop.htfCandles.htf3', 'HTF 3'),
    msg('desktop.htfCandles.htf4', 'HTF 4'),
    msg('desktop.htfCandles.htf5', 'HTF 5'),
    msg('desktop.htfCandles.htf6', 'HTF 6'),
];
const SLOT_DEFAULTS = ['5', '15', '60', '240', 'D', 'W'];

const traceRow = (k: string, title: LocalizableInput['title']): LocalizableInput[] => [
    { key: `trace_${k}_color`, title, type: 'color', defval: fade(COLOR.gray, 50), group: G.trace, inline: `trace_${k}` },
    { key: `trace_${k}_style`, title: '', type: 'string', defval: '····', options: TRACE_STYLES, group: G.trace, inline: `trace_${k}` },
    { key: `trace_${k}_size`, title: '', type: 'int', defval: 1, min: 1, max: 4, group: G.trace, inline: `trace_${k}` },
];

const INPUTS = schema(
    [
        ...SLOT_DEFAULTS.flatMap((tf, i): LocalizableInput[] => [
            { key: `htf${i + 1}_show`, title: SLOT_TITLES[i]!, type: 'bool', defval: true, inline: `htf${i + 1}` },
            { key: `htf_${i + 1}`, title: '', type: 'timeframe', defval: tf, inline: `htf${i + 1}` },
            { key: `htf${i + 1}_max`, title: '', type: 'int', defval: 10, min: 1, inline: `htf${i + 1}` },
        ]),
        { key: 'max_sets', title: msg('desktop.htfCandles.maxSets', 'Limit to next HTFs only'), type: 'int', defval: 6, min: 1, max: 6 },
        { key: 'use_custom_daily', title: msg('desktop.htfCandles.customDaily', 'Custom daily candle open'), type: 'bool', defval: false, inline: 'customdaily' },
        { key: 'custom_daily', title: '', type: 'string', defval: 'Midnight', options: ['Midnight', '8:30', '9:30'], inline: 'customdaily' },
        { key: 'bull_body', title: msg('desktop.htfCandles.body', 'Body'), type: 'color', defval: fade(COLOR.green, 10), group: G.style, inline: 'body' },
        { key: 'bear_body', title: '', type: 'color', defval: fade(COLOR.red, 10), group: G.style, inline: 'body' },
        { key: 'bull_border', title: msg('desktop.htfCandles.borders', 'Borders'), type: 'color', defval: fade(COLOR.black, 10), group: G.style, inline: 'borders' },
        { key: 'bear_border', title: '', type: 'color', defval: fade(COLOR.black, 10), group: G.style, inline: 'borders' },
        { key: 'bull_wick', title: msg('desktop.htfCandles.wick', 'Wick'), type: 'color', defval: fade(COLOR.black, 10), group: G.style, inline: 'wick' },
        { key: 'bear_wick', title: '', type: 'color', defval: fade(COLOR.black, 10), group: G.style, inline: 'wick' },
        { key: 'offset', title: msg('desktop.htfCandles.offset', 'Padding from current candles'), type: 'int', defval: 10, min: 1, group: G.style },
        { key: 'buffer', title: msg('desktop.htfCandles.buffer', 'Space between candles'), type: 'int', defval: 1, min: 1, max: 4, group: G.style },
        { key: 'htf_buffer', title: msg('desktop.htfCandles.htfBuffer', 'Space between higher timeframes'), type: 'int', defval: 10, min: 1, max: 10, group: G.style },
        { key: 'width', title: msg('desktop.htfCandles.width', 'Candle Width'), type: 'int', defval: 1, min: 1, max: 4, group: G.style },
        { key: 'htf_label_show', title: msg('desktop.htfCandles.htfLabel', 'HTF Label'), type: 'bool', defval: true, group: G.label, inline: 'HTFlabel' },
        { key: 'htf_label_color', title: '', type: 'color', defval: fade(COLOR.black, 10), group: G.label, inline: 'HTFlabel' },
        { key: 'htf_label_size', title: '', type: 'string', defval: 'large', options: SIZES, group: G.label, inline: 'HTFlabel' },
        { key: 'label_position', title: msg('desktop.htfCandles.labelPositions', 'Label Positions'), type: 'string', defval: 'Both', options: ['Both', 'Top', 'Bottom'], group: G.label },
        { key: 'label_alignment', title: msg('desktop.htfCandles.labelAlignment', 'Label Alignment'), type: 'string', defval: 'Align', options: ['Align', 'Follow Candles'], group: G.label },
        { key: 'htf_timer_show', title: msg('desktop.htfCandles.timer', 'Remaining time'), type: 'bool', defval: true, group: G.label, inline: 'timer' },
        { key: 'htf_timer_color', title: '', type: 'color', defval: fade(COLOR.black, 10), group: G.label, inline: 'timer' },
        { key: 'htf_timer_size', title: '', type: 'string', defval: 'normal', options: SIZES, group: G.label, inline: 'timer' },
        { key: 'daily_name', title: msg('desktop.htfCandles.intervalValue', 'Interval Value'), type: 'bool', defval: false, group: G.label, inline: 'dow' },
        { key: 'dow_color', title: '', type: 'color', defval: COLOR.black, group: G.label, inline: 'dow' },
        { key: 'dow_size', title: '', type: 'string', defval: 'small', options: SIZES, group: G.label, inline: 'dow' },
        { key: 'fvg_show', title: msg('desktop.htfCandles.fvg', 'Fair Value Gap'), type: 'bool', defval: true, group: G.imbalance, inline: 'fvg' },
        { key: 'fvg_color', title: '', type: 'color', defval: fade(COLOR.gray, 80), group: G.imbalance, inline: 'fvg' },
        { key: 'vi_show', title: msg('desktop.htfCandles.vi', 'Volume Imbalance'), type: 'bool', defval: true, group: G.imbalance, inline: 'vi' },
        { key: 'vi_color', title: '', type: 'color', defval: fade(COLOR.red, 50), group: G.imbalance, inline: 'vi' },
        { key: 'trace_show', title: msg('desktop.htfCandles.trace', 'Trace lines'), type: 'bool', defval: false, group: G.trace },
        ...traceRow('o', msg('desktop.htfCandles.trace.open', 'Open')),
        ...traceRow('c', msg('desktop.htfCandles.trace.close', 'Close')),
        ...traceRow('h', msg('desktop.htfCandles.trace.high', 'High')),
        ...traceRow('l', msg('desktop.htfCandles.trace.low', 'Low')),
        { key: 'trace_anchor', title: msg('desktop.htfCandles.traceAnchor', 'Anchor to'), type: 'string', defval: 'First Timeframe', options: ['First Timeframe', 'Last Timeframe'], group: G.trace },
        { key: 'label_show', title: msg('desktop.htfCandles.priceLabel', 'Price Label'), type: 'bool', defval: false, inline: 'label' },
        { key: 'label_color', title: '', type: 'color', defval: fade(COLOR.black, 10), inline: 'label' },
        { key: 'label_size', title: '', type: 'string', defval: 'small', options: SIZES, inline: 'label' },
    ],
    GROUPS,
);

/** Every input the higher-timeframe candles take, as the settings dialog lists them. */
export const htfInputs = () => INPUTS;

type CustomDaily = 'Midnight' | '8:30' | '9:30';
interface TraceStyle {
    color: string;
    style: LineStyle;
    width: number;
}
interface Slot {
    show: boolean;
    /** The timeframe as typed, which names the set. */
    raw: string;
    tf: string;
    size: number;
}
export interface HtfSettings {
    chartSeconds: number;
    slots: Slot[];
    maxSets: number;
    customDaily: CustomDaily | null;
    bull: { body: string; border: string; wick: string };
    bear: { body: string; border: string; wick: string };
    offset: number;
    buffer: number;
    htfBuffer: number;
    width: number;
    labelShow: boolean;
    labelColor: string;
    labelSize: BoxTextSize;
    labelTop: boolean;
    labelBottom: boolean;
    align: boolean;
    timerShow: boolean;
    timerColor: string;
    timerSize: BoxTextSize;
    dailyName: boolean;
    dowColor: string;
    dowSize: BoxTextSize;
    fvg: string | null;
    vi: string | null;
    trace: { o: TraceStyle; c: TraceStyle; h: TraceStyle; l: TraceStyle } | null;
    traceLast: boolean;
    price: { color: string; size: BoxTextSize } | null;
}

export function htfSettings(inputs: Record<string, InputValue>, chartTimeframe: string): HtfSettings {
    const d = defaults(INPUTS);
    const s = (key: string) => str(inputs, key, String(d[key]));
    const n = (key: string) => num(inputs, key, Number(d[key]));
    const b = (key: string) => bool(inputs, key, d[key] === true);
    const trace = (k: string): TraceStyle => ({ color: s(`trace_${k}_color`), style: LINE_STYLE[s(`trace_${k}_style`)] ?? 'dotted', width: n(`trace_${k}_size`) });
    const position = s('label_position');
    return {
        chartSeconds: timeframeSeconds(chartTimeframe),
        // An empty timeframe is the chart's own, which never draws.
        slots: [1, 2, 3, 4, 5, 6].map((i) => {
            const raw = String(inputs[`htf_${i}`] ?? d[`htf_${i}`]) || chartTimeframe;
            return { show: b(`htf${i}_show`), raw, tf: normalizeTimeframe(raw), size: Math.max(1, Math.round(n(`htf${i}_max`))) };
        }),
        maxSets: Math.min(6, Math.max(1, Math.round(n('max_sets')))),
        customDaily: b('use_custom_daily') ? (s('custom_daily') as CustomDaily) : null,
        bull: { body: s('bull_body'), border: s('bull_border'), wick: s('bull_wick') },
        bear: { body: s('bear_body'), border: s('bear_border'), wick: s('bear_wick') },
        offset: Math.round(n('offset')),
        buffer: Math.round(n('buffer')),
        htfBuffer: Math.round(n('htf_buffer')),
        width: Math.round(n('width')) * 2,
        labelShow: b('htf_label_show'),
        labelColor: s('htf_label_color'),
        labelSize: textSize(s('htf_label_size')),
        labelTop: position !== 'Bottom',
        labelBottom: position !== 'Top',
        align: s('label_alignment') === 'Align',
        timerShow: b('htf_timer_show'),
        timerColor: s('htf_timer_color'),
        timerSize: textSize(s('htf_timer_size')),
        dailyName: b('daily_name'),
        dowColor: s('dow_color'),
        dowSize: textSize(s('dow_size')),
        fvg: b('fvg_show') ? s('fvg_color') : null,
        vi: b('vi_show') ? s('vi_color') : null,
        trace: b('trace_show') ? { o: trace('o'), c: trace('c'), h: trace('h'), l: trace('l') } : null,
        traceLast: s('trace_anchor') === 'Last Timeframe',
        price: b('label_show') ? { color: s('label_color'), size: textSize(s('label_size')) } : null,
    };
}

/** A set draws when its timeframe is a day or more above the chart's, or a whole multiple of it. */
export const validTimeframe = (htfSeconds: number, chartSeconds: number): boolean =>
    (htfSeconds >= 86_400 && htfSeconds > chartSeconds) || (chartSeconds < htfSeconds && Number.isInteger(htfSeconds / chartSeconds));

/** The name a set is labelled with: `5m`, `4H`, `1D`. */
export function timeframeName(raw: string): string {
    const seconds = timeframeSeconds(raw);
    if (seconds < 60) return `${seconds}s`;
    if (seconds < 3600) return `${seconds / 60}m`;
    if (seconds < 86_400) return `${seconds / 3600}H`;
    return /^\d/.test(raw) ? raw : `1${raw}`;
}

const addMonths = (t: number, k: number): number => {
    const d = new Date(t);
    return Date.UTC(d.getUTCFullYear(), d.getUTCMonth() + k, d.getUTCDate(), d.getUTCHours(), d.getUTCMinutes());
};

/** When the period opening at `start` closes, rolled forward by whole periods until it is after `now`. */
export function nextClose(start: number, tf: string, now: number): number {
    const step = tf === 'M' ? timeframeSeconds('M') * 1000 : timeframeToMs(tf);
    let close = tf === 'M' ? addMonths(start, 1) : start + step;
    if (close <= now) close += step * Math.ceil((now - close + 1) / step);
    return close;
}

const pad = (v: number) => String(v).padStart(2, '0');

/** Time left as `SS`, `MM:SS`, `HH:MM:SS` or `ND HH:MM:SS`. */
export function countdownText(ms: number): string {
    const total = ms / 1000;
    const days = Math.floor(total / 86_400);
    const hours = Math.floor((total - days * 86_400) / 3600);
    const minutes = Math.floor((total - days * 86_400 - hours * 3600) / 60);
    const seconds = Math.floor(total - days * 86_400 - hours * 3600 - minutes * 60);
    let r = pad(seconds);
    if (minutes > 0 || hours > 0 || days > 0) r = `${pad(minutes)}:${r}`;
    if (hours > 0 || days > 0) r = `${pad(hours)}:${r}`;
    if (days > 0) r = `${days}D ${r}`;
    return r;
}

const ny = zoneOffset('America/New_York');
const ANCHOR_MINUTE: Record<CustomDaily, number> = { Midnight: 0, '8:30': 510, '9:30': 570 };

/** The New York anchor a custom daily candle holding `t` opened at. Mid-day anchors skip Saturdays. */
export function customDayStart(t: number, mode: CustomDaily): number {
    const anchor = ANCHOR_MINUTE[mode];
    const { minute, dow, day } = wallClock(t, ny);
    let back = minute < anchor ? 1 : 0;
    if (anchor > 0 && ((dow - back + 6) % 7) + 1 === 7) back += 1;
    const local = (day - back) * DAY + anchor * MINUTE;
    return local - ny(local - ny(t));
}

/** A source bar of a set; `first` is when its first trade printed (an anchored candle opens before it). */
type Source = OHLCV & { first?: number };

/** Group 30-minute bars into New York-anchored daily candles. */
export function anchoredDays(bars: readonly OHLCV[], mode: CustomDaily): Source[] {
    const out: Source[] = [];
    for (const b of bars) {
        const time = customDayStart(b.time, mode);
        const c = out[out.length - 1];
        if (c && c.time === time) {
            c.high = Math.max(c.high, b.high);
            c.low = Math.min(c.low, b.low);
            c.close = b.close;
        } else out.push({ time, first: b.time, open: b.open, high: b.high, low: b.low, close: b.close });
    }
    return out;
}

/** One drawn candle; the indices are chart bars, used by the trace lines of the forming one. */
interface Candle {
    time: number;
    first: number;
    o: number;
    h: number;
    l: number;
    c: number;
    oIdx: number;
    cIdx: number;
    hIdx: number;
    lIdx: number;
}

/** Where the period holding `t` opened: the source bar it falls in, else the next on that bar's grid. */
function periodStart(tf: string, source: readonly Source[], t: number, custom: CustomDaily | null): number | null {
    if (custom) return customDayStart(t, custom);
    let i = source.length - 1;
    while (i >= 0 && source[i]!.time > t) i--;
    const c = source[i];
    if (!c) return null;
    if (tf === 'M') {
        let start = c.time;
        while (addMonths(start, 1) <= t) start = addMonths(start, 1);
        return start;
    }
    const step = timeframeToMs(tf);
    return c.time + Math.floor((t - c.time) / step) * step;
}

/**
 * A set's candles, newest first: the closed ones as the source has them, the forming one from the
 * source's bar for the period merged with the chart's own bars in it. In a replay the source bar of
 * the forming period gives only its open: the rest of it lies after the replayed time.
 */
export function setCandles(tf: string, source: readonly Source[], bars: readonly OHLCV[], size: number, live: boolean, custom: CustomDaily | null): Candle[] {
    const last = bars[bars.length - 1];
    if (!last) return [];
    const start = periodStart(tf, source, last.time, custom);
    if (start === null) return [];
    let j = bars.length - 1;
    while (j > 0 && bars[j - 1]!.time >= start) j--;
    let hIdx = j;
    let lIdx = j;
    for (let i = j + 1; i < bars.length; i++) {
        if (bars[i]!.high > bars[hIdx]!.high) hIdx = i;
        if (bars[i]!.low < bars[lIdx]!.low) lIdx = i;
    }
    const f = source.find((s) => s.time === start);
    const o = f ? f.open : bars[j]!.open;
    const merged = live && f;
    const forming: Candle = {
        time: start,
        first: f?.first ?? f?.time ?? bars[j]!.time,
        o,
        h: Math.max(merged ? f.high : o, bars[hIdx]!.high),
        l: Math.min(merged ? f.low : o, bars[lIdx]!.low),
        c: last.close,
        oIdx: j,
        cIdx: bars.length - 1,
        hIdx,
        lIdx,
    };
    const closed: Candle[] = [];
    for (let i = source.length - 1; i >= 0 && closed.length < size - 1; i--) {
        const s = source[i]!;
        if (s.time >= start) continue;
        closed.push({ time: s.time, first: s.first ?? s.time, o: s.open, h: s.high, l: s.low, c: s.close, oIdx: -1, cIdx: -1, hIdx: -1, lIdx: -1 });
    }
    return [forming, ...closed];
}

const LETTERS = ['S', 'M', 'T', 'W', 'T', 'F', 'S'];

/** The interval value under a candle: weekday letter for days, minute or hour of the open for intraday, month number. */
function intervalValue(tf: string, c: Candle): string {
    const seconds = timeframeSeconds(tf);
    // shortcut: a trading day is taken to start at 17:00 New York (forex and CFD hours), so its weekday is the one 7 hours after its first bar.
    if (seconds === 86_400) return LETTERS[wallClock(c.first + 7 * HOUR, ny).dow - 1]!;
    if (tf === 'M') return String(new Date(c.time + ny(c.time)).getUTCMonth() + 1);
    if (seconds < 3600) return String(wallClock(c.time, ny).minute % 60);
    if (seconds < 86_400) return String(Math.floor(wallClock(c.time, ny).minute / 60));
    return '';
}

interface SetView {
    slot: number;
    raw: string;
    tf: string;
    candles: Candle[];
}

/** The drawings of the drawn sets, right of the bar at index `base`; `now` is the time the countdowns count from. */
export function renderHtf(sets: readonly SetView[], s: HtfSettings, base: number, now: number): NativeIndicatorOutput {
    const boxes: DrawingBox[] = [];
    const bodies: DrawingBox[] = [];
    const lines: DrawingLine[] = [];
    const labels: DrawingLabel[] = [];
    const box = (id: string, l: number, top: number, r: number, bottom: number, fill: string, border?: string): DrawingBox => ({
        id, paneId: '', xloc: 'bar_index', left: Math.min(l, r), top: Math.max(top, bottom), right: Math.max(l, r), bottom: Math.min(top, bottom), extend: 'none',
        bgColor: fill, ...(border ? { borderColor: border } : {}), borderWidth: 1, borderStyle: 'solid',
        textSize: 'auto', hAlign: 'center', vAlign: 'center', wrap: false, fontFamily: 'default', bold: false, italic: false,
    });
    const line = (id: string, x1: number, y1: number, x2: number, y2: number, color: string, style: LineStyle = 'solid', width = 1): DrawingLine => ({
        id, paneId: '', xloc: 'bar_index', x1, y1, x2, y2, extend: 'none', color, invisible: false, width, style, arrowLeft: false, arrowRight: false,
    });
    const label = (id: string, x: number, y: number, text: string, style: LabelStyle, textColor: string, size: BoxTextSize): DrawingLabel => ({
        id, paneId: '', xloc: 'bar_index', x, y, yloc: 'price', text, style, noFill: true, textColor, size, textAlign: 'center', fontFamily: 'default',
    });
    const allHigh = Math.max(...sets.flatMap((v) => v.candles.map((c) => c.h)), 0);
    let traced: { set: SetView; left: number; mid: number; right: number } | null = null;
    const lastCount = Math.min(s.slots.filter((x) => x.show).length, s.maxSets);
    let offset = s.offset;
    sets.forEach((set, n) => {
        const size = set.candles.length;
        const at = (i: number) => base + offset + (s.width + s.buffer) * (size - i - 1);
        set.candles.forEach((c, i) => {
            const left = at(i);
            const mid = left + s.width / 2;
            const look = c.c > c.o ? s.bull : s.bear;
            const id = `htf${set.slot}.${i}`;
            bodies.push(box(`${id}.body`, left, Math.max(c.o, c.c), left + s.width, Math.min(c.o, c.c), look.body, look.border));
            lines.push(line(`${id}.wickUp`, mid, c.h, mid, Math.max(c.o, c.c), look.wick), line(`${id}.wickDown`, mid, Math.min(c.o, c.c), mid, c.l, look.wick));
            if (s.dailyName) labels.push(label(`${id}.dow`, mid, c.h, intervalValue(set.tf, c), 'label_down', s.dowColor, s.dowSize));
        });
        const left = (i: number) => at(i);
        const right = (i: number) => at(i) + s.width;
        if (s.fvg) {
            for (let i = 0; i + 2 < size && size > 3; i++) {
                const c1 = set.candles[i]!;
                const c2 = set.candles[i + 2]!;
                if (c1.l > c2.h && Math.min(c1.o, c1.c) > Math.max(c2.o, c2.c)) boxes.push(box(`htf${set.slot}.${i}.fvg`, left(i + 2), c2.h, right(i), c1.l, s.fvg));
                if (c1.h < c2.l && Math.max(c1.o, c1.c) < Math.min(c2.o, c2.c)) boxes.push(box(`htf${set.slot}.${i}.fvg`, right(i), c1.h, left(i + 2), c2.l, s.fvg));
            }
        }
        if (s.vi) {
            for (let i = 0; i + 1 < size && size > 2; i++) {
                const c1 = set.candles[i]!;
                const c2 = set.candles[i + 1]!;
                if (c1.l < c2.h && Math.min(c1.o, c1.c) > Math.max(c2.o, c2.c)) boxes.push(box(`htf${set.slot}.${i}.vi`, left(i + 1), Math.min(c1.o, c1.c), right(i), Math.max(c2.o, c2.c), s.vi));
                if (c1.h > c2.l && Math.max(c1.o, c1.c) < Math.min(c2.o, c2.c)) boxes.push(box(`htf${set.slot}.${i}.vi`, right(i), Math.min(c2.o, c2.c), left(i + 1), Math.max(c1.o, c1.c), s.vi));
            }
        }
        if (s.labelShow && size > 0) {
            const top = s.align ? allHigh : Math.max(...set.candles.map((c) => c.h), 0);
            const bottom = Math.min(...(s.align ? sets.flatMap((v) => v.candles) : set.candles).map((c) => c.l), top);
            const x = base + offset + ((s.width + s.buffer) * (size - 1)) / 2;
            const name = timeframeName(set.raw);
            const timer = `(${countdownText(nextClose(set.candles[0]!.time, set.tf, now) - now)})${s.dailyName ? '\n' : ''}`;
            const id = `htf${set.slot}`;
            if (s.labelTop) {
                labels.push(label(`${id}.nameTop`, x, top, `${name}${s.timerShow ? '\n' : ''}${s.dailyName ? '\n' : ''}`, 'label_down', s.labelColor, s.labelSize));
                if (s.timerShow) labels.push(label(`${id}.timerTop`, x, top, timer, 'label_down', s.timerColor, s.timerSize));
            }
            if (s.labelBottom) {
                labels.push(label(`${id}.nameBottom`, x, bottom, `${s.timerShow ? '\n' : ''}${name}`, 'label_up', s.labelColor, s.labelSize));
                if (s.timerShow) labels.push(label(`${id}.timerBottom`, x, bottom, timer, 'label_up', s.timerColor, s.timerSize));
            }
        }
        // The script drew one set of trace lines and each anchored set redrew it, so the last one shows.
        const anchored = s.traceLast ? (set.slot === 1 ? s.maxSets === 1 : set.slot === 6 || n === lastCount - 1) : n === 0;
        if (s.trace && anchored && size > 0) traced = { set, left: at(0), mid: at(0) + s.width / 2, right: at(0) + s.width };
        offset += size * s.width + (size > 0 ? (size - 1) * s.buffer : 0) + s.htfBuffer;
    });
    const t = traced as { set: SetView; left: number; mid: number; right: number } | null;
    if (s.trace && t) {
        const c = t.set.candles[0]!;
        const id = `htf${t.set.slot}.trace`;
        const rows: Array<[keyof NonNullable<HtfSettings['trace']>, number, number, number]> = [
            ['o', c.oIdx, c.o, t.left],
            ['c', c.cIdx, c.c, t.left],
            ['h', c.hIdx, c.h, t.mid],
            ['l', c.lIdx, c.l, t.mid],
        ];
        for (const [k, idx, price, to] of rows) {
            if (base - idx >= 5000) continue;
            const look = s.trace[k];
            lines.push(line(`${id}.${k}`, idx, price, to, price, look.color, look.style, look.width));
            if (s.price) labels.push(label(`${id}.${k}.price`, t.right, price, priceText(price), 'label_left', s.price.color, s.price.size));
        }
    }
    return { boxes: [...boxes, ...bodies], lines, labels };
}

/** The sets that draw, in order, as the script picked them: the first enabled one always, the rest up to the limit. */
export function drawnSlots(s: HtfSettings): number[] {
    const last = Math.min(s.slots.filter((x) => x.show).length, s.maxSets);
    const out: number[] = [];
    s.slots.forEach((slot, i) => {
        if (!slot.show || !validTimeframe(timeframeSeconds(slot.tf), s.chartSeconds)) return;
        if (i > 0 && out.length >= last) return;
        out.push(i);
    });
    return out;
}

interface SetState {
    source: Source[] | null;
    /** The forming period the source answered for: a new one asks the source again. */
    asked: number | null;
    pending: boolean;
    token: number;
}

/**
 * Higher-timeframe candles drawn right of the last bar. Each set's bars come from the chart's data
 * source at that set's own timeframe, so every set shows its full count; the forming candle follows
 * the chart's ticks, and the countdowns run on a one-second clock while the chart is live.
 */
export class HtfCandlesIndicator implements NativeIndicator {
    private ctx: NativeIndicatorContext | null = null;
    private settings: HtfSettings | null = null;
    private states: SetState[] = [];
    private clock: (() => void) | null = null;

    constructor(private readonly seconds = new SecondClock()) {}

    start(ctx: NativeIndicatorContext, inputs: Record<string, InputValue>): void {
        this.ctx = ctx;
        this.setInputs(inputs);
        this.resume();
    }

    onBars(): void {
        this.render();
    }

    onViewport(): void {}

    setInputs(inputs: Record<string, InputValue>): void {
        if (!this.ctx) return;
        this.settings = htfSettings(inputs, this.ctx.timeframe);
        for (const st of this.states) st.token++;
        this.states = this.settings.slots.map(() => ({ source: null, asked: null, pending: false, token: 0 }));
        this.render();
    }

    suspend(): void {
        this.clock?.();
        this.clock = null;
    }

    resume(): void {
        if (!this.ctx) return;
        // A replay's countdowns count from the replayed time, which only moves with its bars.
        if (this.ctx.live && !this.clock) this.clock = this.seconds.onTick(() => this.render());
        this.render();
    }

    stop(): void {
        this.suspend();
        for (const st of this.states) st.token++;
        this.ctx = null;
    }

    private render(): void {
        const ctx = this.ctx;
        const s = this.settings;
        if (!ctx || !s) return;
        const bars = ctx.bars();
        const last = bars[bars.length - 1];
        const sets: SetView[] = [];
        for (const i of drawnSlots(s)) {
            const slot = s.slots[i]!;
            const st = this.states[i]!;
            const custom = s.customDaily && timeframeSeconds(slot.tf) === 86_400 ? s.customDaily : null;
            const candles = last && st.source ? setCandles(slot.tf, st.source, bars, slot.size, ctx.live, custom) : [];
            if (last && !st.pending && (!st.source || (candles[0]?.time ?? null) !== st.asked)) void this.fetch(i, slot, custom, last.time);
            sets.push({ slot: i + 1, raw: slot.raw, tf: slot.tf, candles });
        }
        const now = ctx.live ? Math.floor(Date.now() / 1000) * 1000 : last ? last.time + timeframeToMs(normalizeTimeframe(ctx.timeframe)) : 0;
        ctx.emit(renderHtf(sets, s, bars.length - 1, now));
    }

    private async fetch(i: number, slot: Slot, custom: CustomDaily | null, lastTime: number): Promise<void> {
        const ctx = this.ctx!;
        const st = this.states[i]!;
        const token = ++st.token;
        const resolved = ctx.data.resolve(ctx.symbol);
        const provider = resolved && ctx.data.providerInstance(resolved.provider);
        // No source for the symbol: the set stays empty instead of asking on every tick.
        if (!resolved || !provider) {
            st.source = [];
            return;
        }
        st.pending = true;
        const range: BarRange = { limit: custom ? Math.ceil((slot.size + 3) * 48 * 1.5) : slot.size + 2 };
        if (ctx.session) range.session = ctx.session;
        if (!ctx.live) range.to = lastTime;
        let bars: OHLCV[] = [];
        try {
            bars = await provider.getBars(resolved.ticker, custom ? '30' : slot.tf, range);
        } catch (e) {
            console.warn(`[desktop] ${slot.tf} candles failed to load (${e instanceof Error ? e.message : String(e)})`);
        } finally {
            st.pending = false;
        }
        if (token !== st.token || this.ctx !== ctx) return;
        // A replay never sees past the bar it stands on, whatever the source returned.
        const kept = ctx.live ? bars : bars.filter((b) => b.time <= lastTime);
        const source: Source[] = custom ? anchoredDays(kept, custom) : kept.map((b) => ({ ...b }));
        // A failed answer keeps what an earlier one gave.
        if (bars.length || !st.source) st.source = source;
        st.asked = setCandles(slot.tf, st.source, ctx.bars(), slot.size, ctx.live, custom)[0]?.time ?? null;
        this.render();
    }
}

export function htfCandlesDescriptor(): NativeIndicatorDescriptor {
    return {
        type: HTF_CANDLES_TYPE,
        title: msg('desktop.htfCandles.title', 'HTF Candles'),
        paneHint: 'price',
        overlay: true,
        waitsForHistory: true,
        inputsSchema: htfInputs,
        defaultInputs: () => defaults(INPUTS),
        create: () => new HtfCandlesIndicator(),
    };
}
