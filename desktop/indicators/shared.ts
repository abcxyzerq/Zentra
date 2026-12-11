// This Source Code Form is subject to the terms of the Mozilla Public License, v. 2.0.
// If a copy of the MPL was not distributed with this file, You can obtain one at https://mozilla.org/MPL/2.0/.
// Ported from "indexlibraryy" (© tradeforopp).
import { msg, type InputSchema, type InputValue, type MessageLike, type BoxTextSize, type LineStyle } from '../../src/plugin';
import { timeframeToMs } from '../../src/data/timeframe';
import { withAlpha } from '../../src/core/color';
import { localizeInput, type LocalizableInput } from '../../src/core/native-indicators/localize';

/** The script's named colors. */
export const COLOR = {
    black: '#363A45',
    blue: '#2962FF',
    gray: '#787B86',
    green: '#4CAF50',
    orange: '#FF9800',
    purple: '#9C27B0',
    red: '#F23645',
    teal: '#089981',
    yellow: '#FDD835',
} as const;

/** `color` at a transparency of 0 (opaque) … 100 (invisible), replacing any alpha it had. */
export const fade = (color: string, transparency: number): string => withAlpha(color, (100 - Math.min(100, Math.max(0, transparency))) / 100);

const OPTION_LABELS: Record<string, MessageLike> = {
    Solid: msg('desktop.indicators.option.solid', 'Solid'),
    Dotted: msg('desktop.indicators.option.dotted', 'Dotted'),
    Dashed: msg('desktop.indicators.option.dashed', 'Dashed'),
    Auto: msg('desktop.indicators.option.auto', 'Auto'),
    Tiny: msg('desktop.indicators.option.tiny', 'Tiny'),
    Small: msg('desktop.indicators.option.small', 'Small'),
    Normal: msg('desktop.indicators.option.normal', 'Normal'),
    Large: msg('desktop.indicators.option.large', 'Large'),
    Huge: msg('desktop.indicators.option.huge', 'Huge'),
    tiny: msg('desktop.indicators.option.tiny', 'Tiny'),
    small: msg('desktop.indicators.option.small', 'Small'),
    normal: msg('desktop.indicators.option.normal', 'Normal'),
    large: msg('desktop.indicators.option.large', 'Large'),
    huge: msg('desktop.indicators.option.huge', 'Huge'),
    'Until Mitigated': msg('desktop.indicators.option.untilMitigated', 'Until Mitigated'),
    'Past Mitigation': msg('desktop.indicators.option.pastMitigation', 'Past Mitigation'),
    'Most Recent': msg('desktop.indicators.option.mostRecent', 'Most Recent'),
    All: msg('desktop.indicators.option.all', 'All'),
    'Bottom Center': msg('desktop.indicators.option.bottomCenter', 'Bottom Center'),
    'Bottom Left': msg('desktop.indicators.option.bottomLeft', 'Bottom Left'),
    'Bottom Right': msg('desktop.indicators.option.bottomRight', 'Bottom Right'),
    'Middle Center': msg('desktop.indicators.option.middleCenter', 'Middle Center'),
    'Middle Left': msg('desktop.indicators.option.middleLeft', 'Middle Left'),
    'Middle Right': msg('desktop.indicators.option.middleRight', 'Middle Right'),
    'Top Center': msg('desktop.indicators.option.topCenter', 'Top Center'),
    'Top Left': msg('desktop.indicators.option.topLeft', 'Top Left'),
    'Top Right': msg('desktop.indicators.option.topRight', 'Top Right'),
    Midnight: msg('desktop.indicators.option.midnight', 'Midnight'),
    Both: msg('desktop.indicators.option.both', 'Both'),
    Top: msg('desktop.indicators.option.top', 'Top'),
    Bottom: msg('desktop.indicators.option.bottom', 'Bottom'),
    Align: msg('desktop.indicators.option.align', 'Align'),
    'Follow Candles': msg('desktop.indicators.option.followCandles', 'Follow Candles'),
    'First Timeframe': msg('desktop.indicators.option.firstTimeframe', 'First Timeframe'),
    'Last Timeframe': msg('desktop.indicators.option.lastTimeframe', 'Last Timeframe'),
    Off: msg('desktop.indicators.option.off', 'Off'),
    Score: msg('desktop.indicators.option.score', 'Score'),
    Required: msg('desktop.indicators.option.required', 'Required'),
};

/** The settings-dialog schema of a list of inputs, its headings and choices shown translated. */
export const schema = (list: readonly LocalizableInput[], groups: Readonly<Record<string, MessageLike>>): InputSchema[] =>
    list.map((input) => localizeInput(input, { groups, options: OPTION_LABELS }));

/** The defaults of a schema, as a value bag. */
export const defaults = (list: readonly InputSchema[]): Record<string, InputValue> => Object.fromEntries(list.map((i) => [i.key, i.defval]));

export const LINE_STYLE: Record<string, LineStyle> = { Solid: 'solid', Dotted: 'dotted', Dashed: 'dashed', '⎯⎯⎯': 'solid', '----': 'dashed', '····': 'dotted' };

/** A size choice (`Normal`, `large`) as a drawing text size. */
export const textSize = (v: InputValue | undefined): BoxTextSize => {
    const s = String(v ?? '').toLowerCase();
    return s === 'auto' || s === 'tiny' || s === 'small' || s === 'large' || s === 'huge' ? s : 'normal';
};

/** A price as label text, without float noise. */
export const priceText = (p: number): string => String(Number(p.toPrecision(10)));

const MINUTE = 60_000;
const HOUR = 3_600_000;
const DAY = 86_400_000;

const mod = (a: number, n: number): number => ((a % n) + n) % n;

/** The time zones the scripts offered: New York follows daylight saving, a GMT choice is a fixed offset. */
export const ZONES = [
    'America/New_York',
    ...Array.from({ length: 12 }, (_, i) => `GMT-${12 - i}`),
    'GMT+0',
    ...Array.from({ length: 14 }, (_, i) => `GMT+${i + 1}`),
] as const;

/** UTC offset in ms of `zone` at a moment, as a function of that moment. */
export function zoneOffset(zone: string): (t: number) => number {
    const fixed = /^GMT([+-])(\d{1,2})$/.exec(zone);
    if (fixed) {
        const off = (fixed[1] === '-' ? -1 : 1) * Number(fixed[2]) * HOUR;
        return () => off;
    }
    let fmt: Intl.DateTimeFormat;
    try {
        fmt = new Intl.DateTimeFormat('en-US', { timeZone: zone, hourCycle: 'h23', year: 'numeric', month: 'numeric', day: 'numeric', hour: 'numeric', minute: 'numeric' });
    } catch {
        return () => 0;
    }
    // A formatter call per bar dominates a long history; offsets only change on whole UTC hours here.
    const cache = new Map<number, number>();
    return (t) => {
        const h = Math.floor(t / HOUR);
        let off = cache.get(h);
        if (off === undefined) {
            const p: Record<string, number> = {};
            for (const part of fmt.formatToParts(h * HOUR)) p[part.type] = Number(part.value);
            off = Date.UTC(p.year!, p.month! - 1, p.day!, p.hour!, p.minute!) - h * HOUR;
            cache.set(h, off);
        }
        return off;
    };
}

/** Wall-clock parts of `t` in a zone: minute of the day and day of the week (1 = Sunday … 7 = Saturday). */
export function wallClock(t: number, offset: (t: number) => number): { minute: number; dow: number; day: number } {
    const local = t + offset(t);
    const day = Math.floor(local / DAY);
    return { minute: mod(Math.floor(local / MINUTE), 1440), dow: mod(day + 4, 7) + 1, day };
}

/** A `HHMM-HHMM[:days]` session. `days` lists 1 = Sunday … 7 = Saturday; absent means every day. */
export interface Session {
    start: number;
    end: number;
    days: readonly number[] | null;
}

export function parseSession(text: string): Session | null {
    const m = /^(\d{2})(\d{2})-(\d{2})(\d{2})(?::([1-7]+))?$/.exec(text.trim());
    if (!m) return null;
    return { start: Number(m[1]) * 60 + Number(m[2]), end: Number(m[3]) * 60 + Number(m[4]), days: m[5] ? [...m[5]].map(Number) : null };
}

/** Whether a bar opening at this wall-clock minute sits in the session. An overnight session
 *  belongs to the day it ends on. */
export function inSession(s: Session, minute: number, dow: number): boolean {
    let inside: boolean;
    let day = dow;
    if (s.start < s.end) inside = minute >= s.start && minute < s.end;
    else if (s.start > s.end) {
        inside = minute >= s.start || minute < s.end;
        if (minute >= s.start) day = (dow % 7) + 1;
    } else inside = true;
    return inside && (s.days === null || s.days.includes(day));
}

/** A timeframe in the chart's vocabulary: `1D`/`1W`/`1M` read as `D`/`W`/`M`. */
export function normalizeTimeframe(tf: string): string {
    const m = /^(\d*)([DWM])$/i.exec(tf.trim());
    if (!m) return tf.trim();
    const unit = m[2]!.toUpperCase();
    return m[1] === '' || m[1] === '1' ? unit : `${m[1]}${unit}`;
}

/** Length of a timeframe in seconds; a month counts as the scripts count it. */
export function timeframeSeconds(tf: string): number {
    const t = normalizeTimeframe(tf);
    return t === 'M' ? 2_628_003 : timeframeToMs(t) / 1000;
}
