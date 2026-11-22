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
    type DrawingBox,
    type DrawingLine,
    type DrawingLabel,
    type DrawingTable,
    type LabelStyle,
    type LineStyle,
    type BoxTextSize,
    type TableCell,
    type TablePosition,
} from '../../src/plugin';
import { sourceText } from '../../src/core/i18n/text';
import { num, str, bool } from '../../src/core/native-indicators/classics/define';
import type { LocalizableInput } from '../../src/core/native-indicators/localize';
import { COLOR, ZONES, LINE_STYLE, fade, schema, defaults, textSize, priceText, zoneOffset, wallClock, parseSession, inSession, timeframeSeconds, type Session } from './shared';

export const KILLZONES_TYPE = 'killzones';

const G = { settings: 'Settings', kz: 'Killzones', pivots: 'Killzone Pivots', range: 'Killzone Range' } as const;
const GROUPS = {
    [G.settings]: msg('desktop.killzones.group.settings', 'Settings'),
    [G.kz]: msg('desktop.killzones.group.killzones', 'Killzones'),
    [G.pivots]: msg('desktop.killzones.group.pivots', 'Killzone Pivots'),
    [G.range]: msg('desktop.killzones.group.range', 'Killzone Range'),
};
const STYLES = ['Solid', 'Dotted', 'Dashed'];
const SIZES = ['Auto', 'Tiny', 'Small', 'Normal', 'Large', 'Huge'];
const POSITIONS = ['Bottom Center', 'Bottom Left', 'Bottom Right', 'Middle Center', 'Middle Left', 'Middle Right', 'Top Center', 'Top Left', 'Top Right'];

/** One killzone's row of inputs: on/off, name, session, color. */
const zoneRow = (id: string, short: string, name: string, session: string, color: string): LocalizableInput[] => {
    const p = { group: G.kz, inline: id.toUpperCase() };
    return [
        { key: `use_${id}`, title: '', type: 'bool', defval: true, ...p },
        { key: `${short}_txt`, title: '', type: 'string', defval: name, ...p },
        { key: id, title: '', type: 'session', defval: session, ...p },
        { key: `${short}_color`, title: '', type: 'color', defval: color, ...p },
    ];
};

const labelRow = (n: number, id: string, hi: string, lo: string, title: LocalizableInput['title']): LocalizableInput[] => [
    { key: `${id}h_str`, title, type: 'string', defval: hi, group: G.pivots, inline: `L_${n}` },
    { key: `${id}l_str`, title: '', type: 'string', defval: lo, group: G.pivots, inline: `L_${n}` },
];

const INPUTS = schema(
    [
        { key: 'max_days', title: msg('desktop.killzones.maxDays', 'Session Drawing Limit'), type: 'int', defval: 20, min: 1, group: G.settings, tooltip: msg('desktop.killzones.maxDays.tip', 'Only this many drawings will be kept on the chart, for each selected drawing type (killzone boxes, pivot lines, etc.).') },
        { key: 'tf_limit', title: msg('desktop.killzones.tfLimit', 'Timeframe Limit'), type: 'timeframe', defval: '30', group: G.settings, tooltip: msg('desktop.killzones.tfLimit.tip', 'Drawings will not appear on timeframes greater than this') },
        { key: 'gmt_tz', title: msg('desktop.killzones.timezone', 'Timezone'), type: 'string', defval: 'America/New_York', options: [...ZONES], group: G.settings, tooltip: msg('desktop.killzones.timezone.tip', 'Note GMT is not adjusted to reflect Daylight Saving Time changes') },
        { key: 'lbl_size', title: msg('desktop.killzones.labelSize', 'Label Size'), type: 'string', defval: 'Normal', options: SIZES, group: G.settings, tooltip: msg('desktop.killzones.labelSize.tip', 'The size of all labels') },
        { key: 'txt_color', title: msg('desktop.killzones.textColor', 'Text Color'), type: 'color', defval: COLOR.black, group: G.settings, tooltip: msg('desktop.killzones.textColor.tip', 'The color of all label and table text') },
        { key: 'use_cutoff', title: msg('desktop.killzones.cutoff', 'Drawing Cutoff Time'), type: 'bool', defval: false, group: G.settings, inline: 'CO', tooltip: msg('desktop.killzones.cutoff.tip', 'When enabled, all pivots will stop extending at this time') },
        { key: 'cutoff', title: '', type: 'session', defval: '1800-1801', group: G.settings, inline: 'CO' },
        { key: 'show_kz', title: msg('desktop.killzones.showBoxes', 'Show Killzone Boxes'), type: 'bool', defval: true, group: G.kz, inline: 'KZ' },
        { key: 'show_kz_text', title: msg('desktop.killzones.showText', 'Display Text'), type: 'bool', defval: true, group: G.kz, inline: 'KZ' },
        ...zoneRow('asia', 'as', 'Asia', '2000-0000', COLOR.blue),
        ...zoneRow('london', 'lo', 'London', '0200-0500', COLOR.red),
        ...zoneRow('nyam', 'na', 'NY AM', '0930-1100', COLOR.teal),
        ...zoneRow('nylu', 'nl', 'NY Lunch', '1200-1300', COLOR.yellow),
        ...zoneRow('nypm', 'np', 'NY PM', '1330-1600', COLOR.purple),
        { key: 'box_transparency', title: msg('desktop.killzones.boxTransparency', 'Box Transparency'), type: 'int', defval: 70, min: 0, max: 100, group: G.kz },
        { key: 'text_transparency', title: msg('desktop.killzones.textTransparency', 'Text Transparency'), type: 'int', defval: 50, min: 0, max: 100, group: G.kz },
        { key: 'show_pivots', title: msg('desktop.killzones.showPivots', 'Show Pivots'), type: 'bool', defval: true, group: G.pivots, inline: 'PV' },
        { key: 'use_alerts', title: msg('desktop.killzones.alerts', 'Alert Broken Pivots'), type: 'bool', defval: true, group: G.pivots, inline: 'PV', tooltip: msg('desktop.killzones.alerts.tip', 'Notify when the most recent session of a killzone has its high or low broken. Needs the show pivots option.') },
        { key: 'show_midpoints', title: msg('desktop.killzones.showMidpoints', 'Show Pivot Midpoints'), type: 'bool', defval: false, group: G.pivots, inline: 'mp' },
        { key: 'stop_midpoints', title: msg('desktop.killzones.stopMidpoints', 'Stop Once Mitigated'), type: 'bool', defval: true, group: G.pivots, inline: 'mp' },
        { key: 'show_labels', title: msg('desktop.killzones.showLabels', 'Show Pivot Labels'), type: 'bool', defval: true, group: G.pivots, inline: 'LB', tooltip: msg('desktop.killzones.showLabels.tip', "Show labels denoting each killzone's high and low. Optionally choose to show the price of each level. Right side will show labels on the right-hand side of the chart until they are reached") },
        { key: 'label_price', title: msg('desktop.killzones.labelPrice', 'Display Price'), type: 'bool', defval: false, group: G.pivots, inline: 'LB' },
        { key: 'label_right', title: msg('desktop.killzones.labelRight', 'Right Side'), type: 'bool', defval: false, group: G.pivots, inline: 'LB' },
        { key: 'ext_pivots', title: msg('desktop.killzones.extendPivots', 'Extend Pivots...'), type: 'string', defval: 'Until Mitigated', options: ['Until Mitigated', 'Past Mitigation'], group: G.pivots },
        { key: 'ext_which', title: msg('desktop.killzones.extendWhich', '...From Which Sessions'), type: 'string', defval: 'All', options: ['Most Recent', 'All'], group: G.pivots },
        ...labelRow(1, 'as', 'AS.H', 'AS.L', msg('desktop.killzones.labels1', 'Killzone 1 Labels')),
        ...labelRow(2, 'lo', 'LO.H', 'LO.L', msg('desktop.killzones.labels2', 'Killzone 2 Labels')),
        ...labelRow(3, 'na', 'NYAM.H', 'NYAM.L', msg('desktop.killzones.labels3', 'Killzone 3 Labels')),
        ...labelRow(4, 'nl', 'NYL.H', 'NYL.L', msg('desktop.killzones.labels4', 'Killzone 4 Labels')),
        ...labelRow(5, 'np', 'NYPM.H', 'NYPM.L', msg('desktop.killzones.labels5', 'Killzone 5 Labels')),
        { key: 'kzp_style', title: msg('desktop.killzones.pivotStyle', 'Pivot Style'), type: 'string', defval: 'Solid', options: STYLES, group: G.pivots, inline: 'KZP' },
        { key: 'kzp_width', title: '', type: 'int', defval: 1, group: G.pivots, inline: 'KZP' },
        { key: 'kzm_style', title: msg('desktop.killzones.midpointStyle', 'Midpoint Style'), type: 'string', defval: 'Dotted', options: STYLES, group: G.pivots, inline: 'KZM' },
        { key: 'kzm_width', title: '', type: 'int', defval: 1, group: G.pivots, inline: 'KZM' },
        { key: 'show_range', title: msg('desktop.killzones.showRange', 'Show Killzone Range'), type: 'bool', defval: false, group: G.range, tooltip: msg('desktop.killzones.showRange.tip', 'Show the most recent ranges of each selected killzone, from high to low') },
        { key: 'show_range_avg', title: msg('desktop.killzones.showAverage', 'Show Average'), type: 'bool', defval: true, group: G.range, tooltip: msg('desktop.killzones.showAverage.tip', 'Show the average range of each selected killzone') },
        { key: 'range_avg', title: msg('desktop.killzones.averageLength', 'Average Length'), type: 'int', defval: 5, min: 0, group: G.range, tooltip: msg('desktop.killzones.averageLength.tip', "This many previous sessions will be used to calculate the average. If there isn't enough data on the current chart, it will use as many sessions as possible") },
        { key: 'range_pos', title: msg('desktop.killzones.tablePosition', 'Table Position'), type: 'string', defval: 'Top Right', options: POSITIONS, group: G.range },
        { key: 'range_size', title: msg('desktop.killzones.tableSize', 'Table Size'), type: 'string', defval: 'Normal', options: SIZES, group: G.range },
    ],
    GROUPS,
);

/** Every input the killzones take, as the settings dialog lists them. */
export const killzoneInputs = () => INPUTS;

const TEXT = {
    killzone: msg('desktop.killzones.table.killzone', 'Killzone'),
    range: msg('desktop.killzones.table.range', 'Range'),
    average: msg('desktop.killzones.table.average', 'Avg ({count})'),
    brokeHigh: msg('desktop.killzones.alert.high', 'Broke {name} High'),
    brokeLow: msg('desktop.killzones.alert.low', 'Broke {name} Low'),
};

/** A pivot (high, low or midpoint) line: it restarts on each new extreme, then extends until mitigated. */
interface Level {
    x1: number;
    x2: number;
    y: number;
    valid: boolean;
}
interface Tag {
    x: number;
    y: number;
    text: string;
    style: LabelStyle;
}
/** One occurrence of a killzone. */
export interface Zone {
    start: number;
    right: number;
    top: number;
    bottom: number;
    hi?: Level;
    lo?: Level;
    md?: Level;
    hiTag?: Tag;
    loTag?: Tag;
}
interface KillzoneDef {
    name: string;
    session: Session;
    color: string;
    hiText: string;
    loText: string;
}
/** A killzone's running state; `zones` newest first. */
export interface KillzoneState {
    def: KillzoneDef;
    prevIn: boolean;
    zones: Zone[];
    ranges: number[];
    range: number;
}

export interface KillzoneSettings {
    maxDays: number;
    drawable: boolean;
    offset: (t: number) => number;
    labelSize: BoxTextSize;
    textColor: string;
    cutoff: Session | null;
    showKz: boolean;
    showKzText: boolean;
    boxTransparency: number;
    textTransparency: number;
    showPivots: boolean;
    useAlerts: boolean;
    showMidpoints: boolean;
    stopMidpoints: boolean;
    showLabels: boolean;
    labelPrice: boolean;
    labelRight: boolean;
    extPast: boolean;
    extCurrent: boolean;
    pivotStyle: LineStyle;
    pivotWidth: number;
    midStyle: LineStyle;
    midWidth: number;
    showRange: boolean;
    showRangeAvg: boolean;
    rangeAvg: number;
    rangePos: TablePosition;
    rangeSize: BoxTextSize;
    zones: KillzoneDef[];
}

const ZONE_IDS = [
    ['asia', 'as'],
    ['london', 'lo'],
    ['nyam', 'na'],
    ['nylu', 'nl'],
    ['nypm', 'np'],
] as const;

export function killzoneSettings(inputs: Record<string, InputValue>, chartTimeframe: string): KillzoneSettings {
    const d = defaults(INPUTS);
    const v = (key: string): InputValue => inputs[key] ?? d[key]!;
    const s = (key: string) => str(inputs, key, String(d[key]));
    const n = (key: string) => num(inputs, key, Number(d[key]));
    const b = (key: string) => bool(inputs, key, d[key] === true);
    const zones: KillzoneDef[] = [];
    for (const [id, short] of ZONE_IDS) {
        const session = parseSession(s(id));
        if (!b(`use_${id}`) || !session) continue;
        zones.push({ name: String(v(`${short}_txt`)), session, color: s(`${short}_color`), hiText: String(v(`${short}h_str`)), loText: String(v(`${short}l_str`)) });
    }
    return {
        maxDays: Math.max(1, Math.round(n('max_days'))),
        drawable: timeframeSeconds(chartTimeframe) <= timeframeSeconds(String(v('tf_limit')) || chartTimeframe),
        offset: zoneOffset(s('gmt_tz')),
        labelSize: textSize(v('lbl_size')),
        textColor: s('txt_color'),
        cutoff: b('use_cutoff') ? parseSession(s('cutoff')) : null,
        showKz: b('show_kz'),
        showKzText: b('show_kz_text'),
        boxTransparency: n('box_transparency'),
        textTransparency: n('text_transparency'),
        showPivots: b('show_pivots'),
        useAlerts: b('use_alerts'),
        showMidpoints: b('show_midpoints'),
        stopMidpoints: b('stop_midpoints'),
        showLabels: b('show_labels'),
        labelPrice: b('label_price'),
        labelRight: b('label_right'),
        extPast: s('ext_pivots') === 'Past Mitigation',
        extCurrent: s('ext_which') === 'Most Recent',
        pivotStyle: LINE_STYLE[s('kzp_style')] ?? 'solid',
        pivotWidth: n('kzp_width'),
        midStyle: LINE_STYLE[s('kzm_style')] ?? 'dotted',
        midWidth: n('kzm_width'),
        showRange: b('show_range'),
        showRangeAvg: b('show_range_avg'),
        rangeAvg: Math.max(0, Math.round(n('range_avg'))),
        rangePos: s('range_pos').toLowerCase().replace(' ', '_') as TablePosition,
        rangeSize: textSize(v('range_size')),
        zones,
    };
}

export const freshStates = (s: KillzoneSettings): KillzoneState[] => s.zones.map((def) => ({ def, prevIn: false, zones: [], ranges: [], range: NaN }));

const copyLevel = (l: Level | undefined): Level | undefined => l && { ...l };
const copyTag = (t: Tag | undefined): Tag | undefined => t && { ...t };

/** A copy the forming bar can change without touching the state frozen at the last closed bar. */
export const cloneStates = (states: readonly KillzoneState[]): KillzoneState[] =>
    states.map((k) => ({
        ...k,
        ranges: [...k.ranges],
        zones: k.zones.map((z) => ({ ...z, hi: copyLevel(z.hi), lo: copyLevel(z.lo), md: copyLevel(z.md), hiTag: copyTag(z.hiTag), loTag: copyTag(z.loTag) })),
    }));

export type BreakHandler = (k: KillzoneState, side: 'high' | 'low', zone: Zone) => void;

const tagText = (s: KillzoneSettings, text: string, price: number): string => (s.labelPrice ? `${text} (${priceText(price)})` : text);

/** Advance every killzone by one bar. `onBreak` hears the most recent session's high or low giving way. */
export function stepBar(states: readonly KillzoneState[], bar: OHLCV, s: KillzoneSettings, onBreak?: BreakHandler): void {
    if (!s.drawable) return;
    const { minute, dow } = wallClock(bar.time, s.offset);
    const cut = s.cutoff !== null && inSession(s.cutoff, minute, dow);
    const { time, high, low } = bar;
    for (const k of states) {
        const t = inSession(k.def.session, minute, dow);
        const tPrev = k.prevIn;
        k.prevIn = t;
        if (t && !tPrev) {
            const z: Zone = { start: time, right: time, top: high, bottom: low };
            if (s.showPivots) {
                z.hi = { x1: time, x2: time, y: high, valid: true };
                z.lo = { x1: time, x2: time, y: low, valid: true };
                if (s.showMidpoints) z.md = { x1: time, x2: time, y: (high + low) / 2, valid: true };
                if (s.showLabels) {
                    z.hiTag = { x: time, y: high, text: tagText(s, k.def.hiText, high), style: s.labelRight ? 'label_left' : 'label_down' };
                    z.loTag = { x: time, y: low, text: tagText(s, k.def.loText, low), style: s.labelRight ? 'label_left' : 'label_up' };
                }
            }
            k.zones.unshift(z);
            if (k.zones.length > s.maxDays) k.zones.pop();
        }
        const live = k.zones[0];
        if (t && live) {
            live.right = time;
            live.top = Math.max(live.top, high);
            live.bottom = Math.min(live.bottom, low);
            k.range = live.top - live.bottom;
            if (live.hi && live.lo) {
                live.hi.x2 = time;
                if (high > live.hi.y) Object.assign(live.hi, { x1: time, y: high });
                live.lo.x2 = time;
                if (low < live.lo.y) Object.assign(live.lo, { x1: time, y: low });
                if (live.md) Object.assign(live.md, { x1: time, x2: time, y: (live.hi.y + live.lo.y) / 2 });
            }
            if (live.hiTag && live.loTag) {
                if (s.labelRight) live.hiTag.x = live.loTag.x = time;
                if (high > live.hiTag.y) Object.assign(live.hiTag, { x: time, y: high, text: tagText(s, k.def.hiText, high) });
                if (low < live.loTag.y) Object.assign(live.loTag, { x: time, y: low, text: tagText(s, k.def.loText, low) });
            }
        }
        if (!t && live && tPrev) {
            k.ranges.unshift(k.range);
            if (k.ranges.length > s.rangeAvg) k.ranges.pop();
        }
        if (!s.showPivots) continue;
        for (let i = 0; i < k.zones.length; i++) {
            if (s.extCurrent && i > 0) break;
            const z = k.zones[i]!;
            if (!z.hi || !z.lo) continue;
            const hiValid = z.hi.valid;
            if (s.extPast || hiValid) {
                z.hi.x2 = time;
                if (z.hiTag && s.labelRight) z.hiTag.x = time;
            }
            if (hiValid && high > z.hi.y) {
                if (i === 0) onBreak?.(k, 'high', z);
                z.hi.valid = false;
                if (z.hiTag && s.labelRight) z.hiTag.style = 'label_down';
            } else if (cut) z.hi.valid = false;
            const loValid = z.lo.valid;
            if (s.extPast || loValid) {
                z.lo.x2 = time;
                if (z.loTag && s.labelRight) z.loTag.x = time;
            }
            if (loValid && low < z.lo.y) {
                if (i === 0) onBreak?.(k, 'low', z);
                z.lo.valid = false;
                if (z.loTag && s.labelRight) z.loTag.style = 'label_up';
            } else if (cut) z.lo.valid = false;
            if (z.md && !t && (!s.stopMidpoints || z.md.valid)) {
                z.md.x2 = time;
                if (z.md.valid && low <= z.md.y && high >= z.md.y) z.md.valid = false;
            }
        }
    }
}

const rangeText = (v: number): string => (Number.isFinite(v) ? String(Number(v.toFixed(8))) : 'NaN');

/** The drawings of a killzone state; `last` is the bar the state stands on. */
export function renderKillzones(states: readonly KillzoneState[], s: KillzoneSettings, last: OHLCV | undefined): NativeIndicatorOutput {
    const boxes: DrawingBox[] = [];
    const lines: DrawingLine[] = [];
    const labels: DrawingLabel[] = [];
    const line = (id: string, l: Level, color: string, style: LineStyle, width: number): DrawingLine => ({
        id, paneId: '', xloc: 'bar_time', x1: l.x1, y1: l.y, x2: l.x2, y2: l.y, extend: 'none', color, invisible: false, width, style, arrowLeft: false, arrowRight: false,
    });
    const label = (id: string, t: Tag): DrawingLabel => ({
        id, paneId: '', xloc: 'bar_time', x: t.x, y: t.y, yloc: 'price', text: t.text, style: t.style, noFill: true, textColor: s.textColor, size: s.labelSize, textAlign: 'center', fontFamily: 'default',
    });
    states.forEach((k, ki) => {
        const fill = s.showKz ? fade(k.def.color, s.boxTransparency) : undefined;
        for (const z of k.zones) {
            const id = `kz${ki}.${z.start}`;
            boxes.push({
                id: `${id}.box`, paneId: '', xloc: 'bar_time', left: z.start, top: z.top, right: z.right, bottom: z.bottom, extend: 'none',
                ...(fill ? { bgColor: fill, borderColor: fill } : {}),
                borderWidth: 1, borderStyle: 'solid',
                ...(s.showKz && s.showKzText ? { text: k.def.name } : {}),
                textColor: fade(k.def.color, s.textTransparency), textSize: 'auto', hAlign: 'center', vAlign: 'center', wrap: false, fontFamily: 'default', bold: false, italic: false,
            });
            if (z.hi) lines.push(line(`${id}.hi`, z.hi, k.def.color, s.pivotStyle, s.pivotWidth));
            if (z.lo) lines.push(line(`${id}.lo`, z.lo, k.def.color, s.pivotStyle, s.pivotWidth));
            if (z.md) lines.push(line(`${id}.md`, z.md, k.def.color, s.midStyle, s.midWidth));
            if (z.hiTag) labels.push(label(`${id}.hiTag`, z.hiTag));
            if (z.loTag) labels.push(label(`${id}.loTag`, z.loTag));
        }
    });
    const out: NativeIndicatorOutput = { boxes, lines, labels };
    if (s.showRange && last) out.tables = [rangeTable(states, s, last)];
    return out;
}

function rangeTable(states: readonly KillzoneState[], s: KillzoneSettings, last: OHLCV): DrawingTable {
    const cell = (text: string, bgColor?: string): TableCell => ({
        text, textColor: s.textColor, ...(bgColor ? { bgColor } : {}), hAlign: 'center', vAlign: 'center', textSize: s.rangeSize, fontFamily: 'default', bold: false, italic: false,
    });
    const stored = states.map((k) => k.ranges.length).filter((n) => n > 0);
    const header = [cell(sourceText(TEXT.killzone)), cell(sourceText(TEXT.range))];
    if (s.showRangeAvg) header.push(cell(sourceText(TEXT.average, { count: stored.length ? Math.min(...stored) : 'NaN' })));
    const { minute, dow } = wallClock(last.time, s.offset);
    const rows = states.map((k) => {
        const color = fade(k.def.color, s.boxTransparency);
        const row = [cell(k.def.name, color), cell(rangeText(k.range), inSession(k.def.session, minute, dow) ? color : undefined)];
        if (s.showRangeAvg) row.push(cell(rangeText(k.ranges.length ? k.ranges.reduce((a, b) => a + b, 0) / k.ranges.length : NaN)));
        return row;
    });
    const cells = [header, ...rows];
    return { id: 'kz.range', paneId: '', position: s.rangePos, columns: header.length, rows: cells.length, frameColor: COLOR.gray, frameWidth: 2, borderColor: COLOR.gray, borderWidth: 1, cells, merges: [] };
}

/**
 * The killzones on the chart, updated on every tick: the state is kept at the last closed bar and
 * the forming bar is replayed over a copy of it, so the live box follows the price at once.
 */
export class KillzonesIndicator implements NativeIndicator {
    private ctx: NativeIndicatorContext | null = null;
    private settings: KillzoneSettings | null = null;
    private states: KillzoneState[] = [];
    /** Index of the last bar folded into `states`, and that bar as it was folded. */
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
        this.settings = killzoneSettings(inputs, this.ctx.timeframe);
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
        if (this.closed < 0 || !at || bars[0]!.time !== this.seen!.first || at.time !== this.seen!.bar.time || at.high !== this.seen!.bar.high || at.low !== this.seen!.bar.low) {
            this.states = freshStates(s);
            this.closed = -1;
            incremental = false;
        }
        const onBreak: BreakHandler | undefined =
            incremental && ctx.live && s.useAlerts && this.alert
                ? (k, side, z) => {
                      const key = `${k.def.name}|${z.start}|${side}`;
                      if (this.fired.has(key)) return;
                      this.fired.add(key);
                      this.alert!(`${ctx.symbol}: ${sourceText(side === 'high' ? TEXT.brokeHigh : TEXT.brokeLow, { name: k.def.name })}`);
                  }
                : undefined;
        for (let i = this.closed + 1; i <= n - 2; i++) stepBar(this.states, bars[i]!, s, onBreak);
        if (n >= 2) {
            this.closed = n - 2;
            this.seen = { first: bars[0]!.time, bar: bars[n - 2]! };
        }
        const last = bars[n - 1];
        const view = last ? cloneStates(this.states) : this.states;
        if (last) stepBar(view, last, s, onBreak);
        ctx.emit(renderKillzones(view, s, last));
    }
}

export function killzonesDescriptor(alert?: (text: string) => void): NativeIndicatorDescriptor {
    return {
        type: KILLZONES_TYPE,
        title: msg('desktop.killzones.title', 'Killzones'),
        paneHint: 'price',
        overlay: true,
        waitsForHistory: true,
        inputsSchema: killzoneInputs,
        defaultInputs: () => defaults(INPUTS),
        create: () => new KillzonesIndicator(alert),
    };
}
