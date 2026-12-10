// This Source Code Form is subject to the terms of the Mozilla Public License, v. 2.0.
// If a copy of the MPL was not distributed with this file, You can obtain one at https://mozilla.org/MPL/2.0/.
// Ported from "indexlibraryy" (© tradeforopp).
import {
    msg,
    type NativeIndicator,
    type NativeIndicatorContext,
    type NativeIndicatorDescriptor,
    type NativeIndicatorOutput,
    type InputValue,
    type OHLCV,
    type DrawingLine,
    type DrawingLabel,
    type BoxTextSize,
    type LineStyle,
} from '../../src/plugin';
import { sourceText } from '../../src/core/i18n/text';
import { num, str, bool } from '../../src/core/native-indicators/classics/define';
import type { LocalizableInput } from '../../src/core/native-indicators/localize';
import { COLOR, ZONES, LINE_STYLE, schema, defaults, textSize, zoneOffset, wallClock, parseSession, inSession, timeframeSeconds, type Session } from './shared';

export const SESSION_LEVELS_TYPE = 'desktop.session-levels';

const G = { settings: 'Settings', dwm: 'Day - Week - Month', open: 'Opening Prices', vertical: 'Timestamps' } as const;
const GROUPS = {
    [G.settings]: msg('desktop.sessionLevels.group.settings', 'Settings'),
    [G.dwm]: msg('desktop.sessionLevels.group.dwm', 'Day - Week - Month'),
    [G.open]: msg('desktop.sessionLevels.group.open', 'Opening Prices'),
    [G.vertical]: msg('desktop.sessionLevels.group.vertical', 'Timestamps'),
};
const STYLES = ['Solid', 'Dotted', 'Dashed'];
const SIZES = ['Auto', 'Tiny', 'Small', 'Normal', 'Large', 'Huge'];
const UNLIMITED = msg('desktop.sessionLevels.unlimited', 'Unlimited');
const UNLIMITED_TIP = msg('desktop.sessionLevels.unlimited.tip', 'Unlimited will show as many of the selected lines as possible. Otherwise, the session drawing limit will be used');

/** One period's row: open line, previous high/low, separators, color. */
const periodRow = (p: 'd' | 'w' | 'm', title: LocalizableInput['title'], sepTip: LocalizableInput['title'], color: string): LocalizableInput[] => {
    const at = { group: G.dwm, inline: `${p.toUpperCase()}O` };
    return [
        { key: `show_${p}_open`, title, type: 'bool', defval: false, ...at },
        { key: `${p}hl`, title: msg('desktop.sessionLevels.highLow', 'High/Low'), type: 'bool', defval: false, ...at },
        { key: `${p}s`, title: msg('desktop.sessionLevels.separators', 'Separators'), type: 'bool', defval: false, ...at, tooltip: sepTip },
        { key: `${p}_color`, title: '', type: 'color', defval: color, ...at },
    ];
};

const OPEN_DEFAULTS = [
    ['True Day Open', '0000-0001'],
    ['06:00', '0600-0601'],
    ['10:00', '1000-1001'],
    ['14:00', '1400-1401'],
    ['00:00', '0000-0001'],
    ['00:00', '0000-0001'],
    ['00:00', '0000-0001'],
    ['00:00', '0000-0001'],
] as const;
const TIME_DEFAULTS = ['0000-0001', '0800-0801', '1000-1001', '1200-1201'] as const;

const INPUTS = schema(
    [
        { key: 'max_days', title: msg('desktop.killzones.maxDays', 'Session Drawing Limit'), type: 'int', defval: 20, min: 1, group: G.settings, tooltip: msg('desktop.sessionLevels.maxDays.tip', 'Only this many drawings will be kept on the chart, for each selected drawing type (open lines, separators, etc.).') },
        { key: 'tf_limit', title: msg('desktop.killzones.tfLimit', 'Timeframe Limit'), type: 'timeframe', defval: '30', group: G.settings, tooltip: msg('desktop.killzones.tfLimit.tip', 'Drawings will not appear on timeframes greater than this') },
        { key: 'gmt_tz', title: msg('desktop.killzones.timezone', 'Timezone'), type: 'string', defval: 'America/New_York', options: [...ZONES], group: G.settings, tooltip: msg('desktop.killzones.timezone.tip', 'Note GMT is not adjusted to reflect Daylight Saving Time changes') },
        { key: 'lbl_size', title: msg('desktop.killzones.labelSize', 'Label Size'), type: 'string', defval: 'Normal', options: SIZES, group: G.settings, tooltip: msg('desktop.killzones.labelSize.tip', 'The size of all labels') },
        { key: 'txt_color', title: msg('desktop.killzones.textColor', 'Text Color'), type: 'color', defval: COLOR.black, group: G.settings, tooltip: msg('desktop.sessionLevels.textColor.tip', 'The color of all label text') },
        { key: 'use_cutoff', title: msg('desktop.killzones.cutoff', 'Drawing Cutoff Time'), type: 'bool', defval: false, group: G.settings, inline: 'CO', tooltip: msg('desktop.sessionLevels.cutoff.tip', 'When enabled, opening price lines stop extending at this time') },
        { key: 'cutoff', title: '', type: 'session', defval: '1800-1801', group: G.settings, inline: 'CO' },
        { key: 'sep_unlimited', title: UNLIMITED, type: 'bool', defval: false, group: G.dwm, tooltip: UNLIMITED_TIP },
        { key: 'alert_HL', title: msg('desktop.sessionLevels.alertHL', 'Alert High/Low Break'), type: 'bool', defval: false, group: G.dwm, tooltip: msg('desktop.sessionLevels.alertHL.tip', 'Notify when a shown previous high or low is traded through') },
        ...periodRow('d', msg('desktop.sessionLevels.dOpen', 'D Open'), msg('desktop.sessionLevels.dSep.tip', 'Mark where a new day begins'), COLOR.blue),
        ...periodRow('w', msg('desktop.sessionLevels.wOpen', 'W Open'), msg('desktop.sessionLevels.wSep.tip', 'Mark where a new week begins'), COLOR.teal),
        ...periodRow('m', msg('desktop.sessionLevels.mOpen', 'M Open'), msg('desktop.sessionLevels.mSep.tip', 'Mark where a new month begins'), COLOR.red),
        { key: 'htf_style', title: msg('desktop.sessionLevels.style', 'Style'), type: 'string', defval: 'Solid', options: STYLES, group: G.dwm, inline: 'D0' },
        { key: 'htf_width', title: '', type: 'int', defval: 1, min: 1, group: G.dwm, inline: 'D0' },
        { key: 'dow_labels', title: msg('desktop.sessionLevels.dowLabels', 'Day of Week Labels'), type: 'bool', defval: true, group: G.dwm, inline: 'DOW' },
        { key: 'dow_yloc', title: '', type: 'string', defval: 'Bottom', options: ['Top', 'Bottom'], group: G.dwm, inline: 'DOW' },
        { key: 'dow_xloc', title: '', type: 'string', defval: 'Midnight', options: ['Midnight', 'Midday'], group: G.dwm, inline: 'DOW' },
        { key: 'dow_hide_wknd', title: msg('desktop.sessionLevels.hideWeekend', 'Hide Weekend Labels'), type: 'bool', defval: true, group: G.dwm },
        { key: 'open_unlimited', title: UNLIMITED, type: 'bool', defval: false, group: G.open, tooltip: UNLIMITED_TIP },
        ...OPEN_DEFAULTS.flatMap(([text, session], i): LocalizableInput[] => {
            const at = { group: G.open, inline: `H${i + 1}` };
            return [
                { key: `use_h${i + 1}`, title: '', type: 'bool', defval: false, ...at },
                { key: `h${i + 1}_text`, title: '', type: 'string', defval: text, ...at },
                { key: `h${i + 1}`, title: '', type: 'session', defval: session, ...at },
                { key: `h${i + 1}_color`, title: '', type: 'color', defval: COLOR.black, ...at },
            ];
        }),
        { key: 'hz_style', title: msg('desktop.sessionLevels.style', 'Style'), type: 'string', defval: 'Dotted', options: STYLES, group: G.open, inline: 'H0' },
        { key: 'hz_width', title: '', type: 'int', defval: 1, min: 1, group: G.open, inline: 'H0' },
        { key: 'v_unlimited', title: UNLIMITED, type: 'bool', defval: false, group: G.vertical, tooltip: UNLIMITED_TIP },
        ...TIME_DEFAULTS.flatMap((session, i): LocalizableInput[] => {
            const at = { group: G.vertical, inline: `V${i + 1}` };
            return [
                { key: `use_v${i + 1}`, title: '', type: 'bool', defval: false, ...at },
                { key: `v${i + 1}`, title: '', type: 'session', defval: session, ...at },
                { key: `v${i + 1}_color`, title: '', type: 'color', defval: COLOR.black, ...at },
            ];
        }),
        { key: 'vl_style', title: msg('desktop.sessionLevels.style', 'Style'), type: 'string', defval: 'Dotted', options: STYLES, group: G.vertical, inline: 'V0' },
        { key: 'vl_width', title: '', type: 'int', defval: 1, min: 1, group: G.vertical, inline: 'V0' },
    ],
    GROUPS,
);

/** Every input the session levels take, as the settings dialog lists them. */
export const sessionLevelInputs = () => INPUTS;

const DAYS = [
    msg('desktop.sessionLevels.sunday', 'SUNDAY'),
    msg('desktop.sessionLevels.monday', 'MONDAY'),
    msg('desktop.sessionLevels.tuesday', 'TUESDAY'),
    msg('desktop.sessionLevels.wednesday', 'WEDNESDAY'),
    msg('desktop.sessionLevels.thursday', 'THURSDAY'),
    msg('desktop.sessionLevels.friday', 'FRIDAY'),
    msg('desktop.sessionLevels.saturday', 'SATURDAY'),
];
const HIT = msg('desktop.sessionLevels.alert.hit', 'Hit {level}');

type Period = 'D' | 'W' | 'M';
const PERIODS: readonly Period[] = ['D', 'W', 'M'];
const DAY = 86_400_000;

/** Which UTC day, Monday-based week or month `t` falls in: the chart's symbols run on UTC. */
export function periodKey(p: Period, t: number): number {
    const day = Math.floor(t / DAY);
    if (p === 'D') return day;
    // 1 January 1970 was a Thursday: shifting by three days starts each week on a Monday.
    if (p === 'W') return Math.floor((day + 3) / 7);
    const d = new Date(t);
    return d.getUTCFullYear() * 12 + d.getUTCMonth();
}

interface PeriodDef {
    p: Period;
    open: boolean;
    hl: boolean;
    sep: boolean;
    color: string;
}
interface TimedDef {
    session: Session;
    color: string;
    text: string;
}

export interface SessionLevelSettings {
    maxDays: number;
    drawable: boolean;
    intraday: boolean;
    offset: (t: number) => number;
    labelSize: BoxTextSize;
    textColor: string;
    cutoff: Session | null;
    sepUnlimited: boolean;
    alertHL: boolean;
    periods: PeriodDef[];
    htfStyle: LineStyle;
    htfWidth: number;
    dowLabels: boolean;
    dowTop: boolean;
    dowMidday: boolean;
    hideWeekend: boolean;
    openUnlimited: boolean;
    opens: TimedDef[];
    hzStyle: LineStyle;
    hzWidth: number;
    vUnlimited: boolean;
    times: TimedDef[];
    vlStyle: LineStyle;
    vlWidth: number;
}

export function sessionLevelSettings(inputs: Record<string, InputValue>, chartTimeframe: string): SessionLevelSettings {
    const d = defaults(INPUTS);
    const s = (key: string) => str(inputs, key, String(d[key]));
    const n = (key: string) => num(inputs, key, Number(d[key]));
    const b = (key: string) => bool(inputs, key, d[key] === true);
    const timed = (prefix: 'h' | 'v', count: number): TimedDef[] => {
        const out: TimedDef[] = [];
        for (let i = 1; i <= count; i++) {
            const session = parseSession(s(`${prefix}${i}`));
            if (b(`use_${prefix}${i}`) && session) out.push({ session, color: s(`${prefix}${i}_color`), text: prefix === 'h' ? s(`h${i}_text`) : '' });
        }
        return out;
    };
    const chartSeconds = timeframeSeconds(chartTimeframe);
    return {
        maxDays: Math.max(1, Math.round(n('max_days'))),
        drawable: chartSeconds <= timeframeSeconds(s('tf_limit') || chartTimeframe),
        intraday: chartSeconds < 86_400,
        offset: zoneOffset(s('gmt_tz')),
        labelSize: textSize(s('lbl_size')),
        textColor: s('txt_color'),
        cutoff: b('use_cutoff') ? parseSession(s('cutoff')) : null,
        sepUnlimited: b('sep_unlimited'),
        alertHL: b('alert_HL'),
        periods: PERIODS.map((p) => {
            const k = p.toLowerCase();
            return { p, open: b(`show_${k}_open`), hl: b(`${k}hl`), sep: b(`${k}s`), color: s(`${k}_color`) };
        }),
        htfStyle: LINE_STYLE[s('htf_style')] ?? 'solid',
        htfWidth: n('htf_width'),
        dowLabels: b('dow_labels'),
        dowTop: s('dow_yloc') === 'Top',
        dowMidday: s('dow_xloc') === 'Midday',
        hideWeekend: b('dow_hide_wknd'),
        openUnlimited: b('open_unlimited'),
        opens: timed('h', 8),
        hzStyle: LINE_STYLE[s('hz_style')] ?? 'dotted',
        hzWidth: n('hz_width'),
        vUnlimited: b('v_unlimited'),
        times: timed('v', 4),
        vlStyle: LINE_STYLE[s('vl_style')] ?? 'dotted',
        vlWidth: n('vl_width'),
    };
}

/** A horizontal level with its label at its right end. */
interface Level {
    x1: number;
    x2: number;
    y: number;
    text: string;
}
/** A vertical line through a bar, drawn from its high to its low and extended both ways. */
interface Mark {
    x: number;
    high: number;
    low: number;
}
interface PeriodState {
    key: number | null;
    o: number;
    h: number;
    l: number;
    ph: number;
    pl: number;
    seps: Mark[];
    opens: Level[];
    highs: Level[];
    lows: Level[];
    hitHigh: boolean;
    hitLow: boolean;
}
interface OpenState {
    prevIn: boolean;
    levels: Level[];
    /** Per level, newest first: whether the cutoff time stopped it. */
    stopped: boolean[];
}
interface TimeState {
    prevIn: boolean;
    marks: Mark[];
}
export interface SessionLevelState {
    periods: PeriodState[];
    opens: OpenState[];
    times: TimeState[];
    prevDow: number | null;
    days: { x: number; dow: number }[];
}

export const freshLevels = (s: SessionLevelSettings): SessionLevelState => ({
    periods: s.periods.map(() => ({ key: null, o: NaN, h: NaN, l: NaN, ph: NaN, pl: NaN, seps: [], opens: [], highs: [], lows: [], hitHigh: false, hitLow: false })),
    opens: s.opens.map(() => ({ prevIn: false, levels: [], stopped: [] })),
    times: s.times.map(() => ({ prevIn: false, marks: [] })),
    prevDow: null,
    days: [],
});

/** A copy the forming bar can change without touching the state frozen at the last closed bar. */
export const cloneLevels = (st: SessionLevelState): SessionLevelState => ({
    periods: st.periods.map((p) => ({ ...p, seps: [...p.seps], opens: p.opens.map((l) => ({ ...l })), highs: p.highs.map((l) => ({ ...l })), lows: p.lows.map((l) => ({ ...l })) })),
    opens: st.opens.map((o) => ({ prevIn: o.prevIn, levels: o.levels.map((l) => ({ ...l })), stopped: [...o.stopped] })),
    times: st.times.map((t) => ({ prevIn: t.prevIn, marks: [...t.marks] })),
    prevDow: st.prevDow,
    days: [...st.days],
});

const trim = <T>(list: T[], max: number, unlimited: boolean): void => {
    if (!unlimited && list.length > max) list.pop();
};

/** Advance the levels by one bar. `onHit` hears a shown previous high or low traded through. */
export function stepLevels(st: SessionLevelState, bar: OHLCV, s: SessionLevelSettings, onHit?: (level: string, since: number) => void): void {
    const { time, open, high, low } = bar;
    s.periods.forEach((def, i) => {
        const p = st.periods[i]!;
        const key = periodKey(def.p, time);
        // The first bar has nothing before it to change from.
        const changed = p.key !== null && key !== p.key;
        p.key = key;
        if (def.open || def.hl) {
            if (changed) {
                p.ph = p.h;
                p.pl = p.l;
                p.o = open;
                p.h = high;
                p.l = low;
            } else {
                p.h = Math.max(high, p.h);
                p.l = Math.min(low, p.l);
            }
        }
        if (!s.drawable) return;
        if (def.sep && changed) {
            p.seps.unshift({ x: time, high, low });
            trim(p.seps, s.maxDays, s.sepUnlimited);
        }
        if (def.open) {
            if (p.opens[0]) p.opens[0].x2 = time;
            if (changed) {
                p.opens.unshift({ x1: time, x2: time, y: p.o, text: `${def.p} OPEN` });
                trim(p.opens, s.maxDays, s.sepUnlimited);
            }
        }
        if (def.hl) {
            if (p.highs[0] && p.lows[0]) p.highs[0].x2 = p.lows[0].x2 = time;
            if (changed) {
                p.highs.unshift({ x1: time, x2: time, y: p.ph, text: `P${def.p}H` });
                p.lows.unshift({ x1: time, x2: time, y: p.pl, text: `P${def.p}L` });
                p.hitHigh = p.hitLow = false;
                trim(p.highs, s.maxDays, s.sepUnlimited);
                trim(p.lows, s.maxDays, s.sepUnlimited);
            }
            if (p.highs[0] && p.lows[0] && s.alertHL) {
                if (!p.hitHigh && high > p.highs[0].y) {
                    p.hitHigh = true;
                    onHit?.(`P${def.p}H`, p.highs[0].x1);
                }
                if (!p.hitLow && low < p.lows[0].y) {
                    p.hitLow = true;
                    onHit?.(`P${def.p}L`, p.lows[0].x1);
                }
            }
        }
    });
    const { minute, dow } = wallClock(time, s.offset);
    s.times.forEach((def, i) => {
        const t = st.times[i]!;
        const inside = inSession(def.session, minute, dow);
        if (s.drawable && inside && !t.prevIn) t.marks.unshift({ x: time, high, low });
        t.prevIn = inside;
        trim(t.marks, s.maxDays, s.vUnlimited);
    });
    const cut = s.cutoff !== null && inSession(s.cutoff, minute, dow);
    s.opens.forEach((def, i) => {
        const o = st.opens[i]!;
        const inside = inSession(def.session, minute, dow);
        if (s.drawable && inside && !o.prevIn) {
            o.levels.unshift({ x1: time, x2: time, y: open, text: def.text });
            o.stopped.unshift(false);
            if (!s.openUnlimited && o.levels.length > s.maxDays) {
                o.levels.pop();
                o.stopped.pop();
            }
        }
        if (s.drawable && !inside && o.levels[0] && !o.stopped[0]) {
            o.levels[0].x2 = time;
            if (cut) o.stopped[0] = true;
        }
        o.prevIn = inside;
    });
    // The midday choice labels each day at its noon bar instead of its first bar.
    const dowNow = wallClock(s.dowMidday ? time - DAY / 2 : time, s.offset).dow;
    if (st.prevDow !== null && dowNow !== st.prevDow) st.days.push({ x: time, dow: dowNow });
    st.prevDow = dowNow;
}

/** The drawings of a session-level state. */
export function renderLevels(st: SessionLevelState, s: SessionLevelSettings): NativeIndicatorOutput {
    const lines: DrawingLine[] = [];
    const labels: DrawingLabel[] = [];
    const line = (id: string, x1: number, y1: number, x2: number, y2: number, color: string, style: LineStyle, width: number, vertical: boolean): DrawingLine => ({
        id, paneId: '', xloc: 'bar_time', x1, y1, x2, y2, extend: vertical ? 'both' : 'none', color, invisible: false, width, style, arrowLeft: false, arrowRight: false,
    });
    const label = (id: string, l: Level): DrawingLabel => ({
        id, paneId: '', xloc: 'bar_time', x: l.x2, y: l.y, yloc: 'price', text: l.text, style: 'label_left', noFill: true, textColor: s.textColor, size: s.labelSize, textAlign: 'center', fontFamily: 'default',
    });
    const level = (id: string, l: Level, color: string, style: LineStyle, width: number): void => {
        // The first period on the chart has no previous high or low to show.
        if (!Number.isFinite(l.y)) return;
        lines.push(line(id, l.x1, l.y, l.x2, l.y, color, style, width, false));
        labels.push(label(`${id}.tag`, l));
    };
    const mark = (id: string, m: Mark, color: string, style: LineStyle, width: number): void => {
        lines.push(line(id, m.x, m.high * 1.0001, m.x, m.low, color, style, width, true));
    };
    s.periods.forEach((def, i) => {
        const p = st.periods[i]!;
        for (const m of p.seps) mark(`${def.p}.sep.${m.x}`, m, def.color, s.htfStyle, s.htfWidth);
        for (const l of p.opens) level(`${def.p}.open.${l.x1}`, l, def.color, s.htfStyle, s.htfWidth);
        for (const l of p.highs) level(`${def.p}.high.${l.x1}`, l, def.color, s.htfStyle, s.htfWidth);
        for (const l of p.lows) level(`${def.p}.low.${l.x1}`, l, def.color, s.htfStyle, s.htfWidth);
    });
    s.times.forEach((def, i) => {
        for (const m of st.times[i]!.marks) mark(`v${i}.${m.x}`, m, def.color, s.vlStyle, s.vlWidth);
    });
    s.opens.forEach((def, i) => {
        for (const l of st.opens[i]!.levels) level(`h${i}.${l.x1}`, l, def.color, s.hzStyle, s.hzWidth);
    });
    if (s.dowLabels && s.intraday) {
        for (const d of st.days) {
            if (s.hideWeekend && (d.dow === 1 || d.dow === 7)) continue;
            labels.push({
                id: `dow.${d.x}`, paneId: '', xloc: 'bar_time', x: d.x, y: 0, yloc: s.dowTop ? 'top' : 'bottom', text: sourceText(DAYS[d.dow - 1]!), style: 'none', noFill: true, textColor: s.textColor, size: 'small', textAlign: 'center', fontFamily: 'default',
            });
        }
    }
    return { lines, labels };
}

/**
 * Day, week and month levels, weekday labels, and the lines of chosen times, updated on every tick:
 * the state is kept at the last closed bar and the forming bar is replayed over a copy of it.
 */
export class SessionLevelsIndicator implements NativeIndicator {
    private ctx: NativeIndicatorContext | null = null;
    private settings: SessionLevelSettings | null = null;
    private state: SessionLevelState | null = null;
    private closed = -1;
    private seen: { first: number; bar: OHLCV } | null = null;
    private readonly fired = new Set<string>();

    constructor(private readonly alert?: (text: string) => void) {}

    start(ctx: NativeIndicatorContext, inputs: Record<string, InputValue>): void {
        this.ctx = ctx;
        this.setInputs(inputs);
    }

    onBars(): void {
        this.update(true);
    }

    onViewport(): void {}

    setInputs(inputs: Record<string, InputValue>): void {
        if (!this.ctx) return;
        this.settings = sessionLevelSettings(inputs, this.ctx.timeframe);
        this.closed = -1;
        this.update(false);
    }

    suspend(): void {}

    resume(): void {
        this.update(false);
    }

    stop(): void {
        this.ctx = null;
    }

    private update(incremental: boolean): void {
        const ctx = this.ctx;
        const s = this.settings;
        if (!ctx || !s) return;
        const bars = ctx.bars();
        const n = bars.length;
        const at = this.seen && bars[this.closed];
        // History landed in front, the bars were cut or a closed bar was healed: fold them again.
        if (!this.state || this.closed < 0 || !at || bars[0]!.time !== this.seen!.first || at.time !== this.seen!.bar.time || at.high !== this.seen!.bar.high || at.low !== this.seen!.bar.low) {
            this.state = freshLevels(s);
            this.closed = -1;
            incremental = false;
        }
        const onHit =
            incremental && ctx.live && this.alert
                ? (level: string, since: number) => {
                      const key = `${level}|${since}`;
                      if (this.fired.has(key)) return;
                      this.fired.add(key);
                      this.alert!(`${ctx.symbol}: ${sourceText(HIT, { level })}`);
                  }
                : undefined;
        for (let i = this.closed + 1; i <= n - 2; i++) stepLevels(this.state, bars[i]!, s, onHit);
        if (n >= 2) {
            this.closed = n - 2;
            this.seen = { first: bars[0]!.time, bar: bars[n - 2]! };
        }
        const last = bars[n - 1];
        const view = last ? cloneLevels(this.state) : this.state;
        if (last) stepLevels(view, last, s, onHit);
        ctx.emit(renderLevels(view, s));
    }
}

export function sessionLevelsDescriptor(alert?: (text: string) => void): NativeIndicatorDescriptor {
    return {
        type: SESSION_LEVELS_TYPE,
        title: msg('desktop.sessionLevels.title', 'Session Levels'),
        paneHint: 'price',
        overlay: true,
        waitsForHistory: true,
        inputsSchema: sessionLevelInputs,
        defaultInputs: () => defaults(INPUTS),
        create: () => new SessionLevelsIndicator(alert),
    };
}
