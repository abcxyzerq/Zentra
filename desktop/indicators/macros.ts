import {
    msg,
    registerRendererLayer,
    type NativeIndicator,
    type NativeIndicatorContext,
    type NativeIndicatorDescriptor,
    type InputValue,
    type OHLCV,
    type LineStyle,
} from '../../src/plugin';
import { num, str, bool } from '../../src/core/native-indicators/classics/define';
import type { LocalizableInput } from '../../src/core/native-indicators/localize';
import { COLOR, ZONES, LINE_STYLE, schema, defaults, zoneOffset, wallClock, parseSession, inSession, timeframeSeconds, type Session } from './shared';

// The macros: short windows, New York time, in which price tends to run for liquidity or rebalance.
// Each window shows as two lines across its full time, one a set distance over the highest price the
// window traded with the label over it, and one the same distance under its lowest. The distance is in
// pixels, so it holds at any zoom; the lines paint on a layer of their own and never move the price scale.

export const MACROS_TYPE = 'macros';

const G = { settings: 'Settings', macros: 'Macros', style: 'Style' } as const;
const GROUPS = {
    [G.settings]: msg('desktop.macros.group.settings', 'Settings'),
    [G.macros]: msg('desktop.macros.group.macros', 'Macros'),
    [G.style]: msg('desktop.macros.group.style', 'Style'),
};

/** The windows, in New York time. */
const MACROS = [
    ['m1', 'London 1', '0233-0300'],
    ['m2', 'London 2', '0403-0430'],
    ['m3', 'NY AM 1', '0850-0910'],
    ['m4', 'NY AM 2', '0950-1010'],
    ['m5', 'NY AM 3', '1050-1110'],
    ['m6', 'NY Lunch', '1150-1210'],
    ['m7', 'NY PM 1', '1310-1340'],
    ['m8', 'NY PM 2', '1515-1545'],
] as const;

const macroRow = (id: string, name: string, session: string): LocalizableInput[] => [
    { key: `use_${id}`, title: name, type: 'bool', defval: true, group: G.macros, inline: id },
    { key: id, title: '', type: 'session', defval: session, group: G.macros, inline: id },
];

const INPUTS = schema(
    [
        { key: 'max_days', title: msg('desktop.macros.maxDays', 'Days to show'), type: 'int', defval: 10, min: 1, group: G.settings },
        { key: 'tf_limit', title: msg('desktop.macros.tfLimit', 'Timeframe Limit'), type: 'timeframe', defval: '15', group: G.settings, tooltip: msg('desktop.macros.tfLimit.tip', 'Macros do not appear on timeframes greater than this') },
        { key: 'gap', title: msg('desktop.macros.gap', 'Distance from Range'), type: 'int', defval: 40, min: 0, max: 400, group: G.settings, tooltip: msg('desktop.macros.gap.tip', "How far the lines sit over the window's high and under its low, in pixels") },
        { key: 'lead_bars', title: msg('desktop.macros.leadBars', 'Show Upcoming'), type: 'int', defval: 10, min: 0, max: 500, group: G.settings, tooltip: msg('desktop.macros.leadBars.tip', 'Draw the next macro this many bars before it starts, around the current price. 0 turns it off') },
        { key: 'tz', title: msg('desktop.macros.timezone', 'Timezone'), type: 'string', defval: 'America/New_York', options: [...ZONES], group: G.settings, tooltip: msg('desktop.macros.timezone.tip', 'Note GMT is not adjusted to reflect Daylight Saving Time changes') },
        ...MACROS.flatMap(([id, name, session]) => macroRow(id, name, session)),
        { key: 'line_color', title: msg('desktop.macros.lineColor', 'Lines'), type: 'color', defval: COLOR.gray, group: G.style, inline: 'LN' },
        { key: 'line_style', title: '', type: 'string', defval: 'Solid', options: ['Solid', 'Dotted', 'Dashed'], group: G.style, inline: 'LN' },
        { key: 'line_width', title: '', type: 'int', defval: 1, min: 1, max: 4, group: G.style, inline: 'LN' },
        { key: 'show_label', title: msg('desktop.macros.showLabel', 'Label'), type: 'bool', defval: true, group: G.style, inline: 'LB' },
        { key: 'label_text', title: '', type: 'string', defval: 'Macro', group: G.style, inline: 'LB' },
        { key: 'label_size', title: msg('desktop.macros.labelSize', 'Label Size'), type: 'string', defval: 'Small', options: ['Tiny', 'Small', 'Normal', 'Large', 'Huge'], group: G.style },
        { key: 'text_color', title: msg('desktop.macros.textColor', 'Text Color'), type: 'color', defval: COLOR.black, group: G.style },
    ],
    GROUPS,
);

export const macroInputs = () => INPUTS;

export interface MacroSettings {
    drawable: boolean;
    maxDays: number;
    offset: (t: number) => number;
    sessions: Session[];
    /** How far ahead an upcoming window shows, in milliseconds; 0 when off. */
    leadMs: number;
    gap: number;
    color: string;
    style: LineStyle;
    width: number;
    label: string | null;
    /** The label's font size in pixels. */
    labelPx: number;
    textColor: string;
}

const LABEL_PX: Record<string, number> = { Tiny: 9, Small: 11, Normal: 12, Large: 14, Huge: 18 };

export function macroSettings(inputs: Record<string, InputValue>, chartTimeframe: string): MacroSettings {
    const d = defaults(INPUTS);
    const s = (key: string) => str(inputs, key, String(d[key]));
    const n = (key: string) => num(inputs, key, Number(d[key]));
    const b = (key: string) => bool(inputs, key, d[key] === true);
    const sessions: Session[] = [];
    for (const [id] of MACROS) {
        const session = parseSession(s(id));
        if (b(`use_${id}`) && session) sessions.push(session);
    }
    return {
        drawable: timeframeSeconds(chartTimeframe) <= timeframeSeconds(s('tf_limit') || chartTimeframe),
        maxDays: Math.max(1, Math.round(n('max_days'))),
        offset: zoneOffset(s('tz')),
        sessions,
        leadMs: Math.max(0, Math.round(n('lead_bars'))) * timeframeSeconds(chartTimeframe) * 1000,
        gap: Math.max(0, Math.round(n('gap'))),
        color: s('line_color'),
        style: LINE_STYLE[s('line_style')] ?? 'solid',
        width: Math.max(1, Math.round(n('line_width'))),
        label: b('show_label') && s('label_text').trim() ? s('label_text') : null,
        labelPx: LABEL_PX[s('label_size')] ?? 11,
        textColor: s('text_color'),
    };
}

/** One window as traded: from its start to its end time, its high and low. */
export interface MacroWindow {
    start: number;
    end: number;
    high: number;
    low: number;
}

export interface MacroState {
    /** Whether the last bar sat in each session. */
    prevIn: boolean[];
    /** Newest first. */
    windows: MacroWindow[];
}

const MINUTE = 60_000;

export const freshState = (s: MacroSettings): MacroState => ({ prevIn: s.sessions.map(() => false), windows: [] });
export const cloneState = (st: MacroState): MacroState => ({ prevIn: [...st.prevIn], windows: st.windows.map((w) => ({ ...w })) });

/** Fold one bar in. A window opens on its session's first bar and spans the session's own clock
 *  time, so a bar that opens a few minutes in still shows the whole window. */
export function stepMacros(st: MacroState, bar: OHLCV, s: MacroSettings): void {
    if (!s.drawable) return;
    const { minute, dow } = wallClock(bar.time, s.offset);
    s.sessions.forEach((session, i) => {
        const inside = inSession(session, minute, dow);
        const was = st.prevIn[i];
        st.prevIn[i] = inside;
        if (!inside) return;
        if (!was) {
            const into = (minute - session.start + 1440) % 1440;
            const start = bar.time - into * MINUTE;
            const length = (session.end - session.start + 1440) % 1440 || 1440;
            st.windows.unshift({ start, end: start + length * MINUTE, high: bar.high, low: bar.low });
            if (st.windows.length > s.maxDays * Math.max(1, s.sessions.length)) st.windows.pop();
            return;
        }
        const w = st.windows.find((x) => bar.time >= x.start && bar.time < x.end);
        if (!w) return;
        w.high = Math.max(w.high, bar.high);
        w.low = Math.min(w.low, bar.low);
    });
}

/** The windows due to open within the lead time after this bar, sized to the bar's own range
 *  until they trade. A session the bar already sits in is left to `stepMacros`. */
export function upcomingMacros(bar: OHLCV, s: MacroSettings): MacroWindow[] {
    if (!s.drawable || s.leadMs <= 0) return [];
    const { minute, dow } = wallClock(bar.time, s.offset);
    const now = bar.time - (bar.time % MINUTE);
    const out: MacroWindow[] = [];
    for (const session of s.sessions) {
        if (inSession(session, minute, dow)) continue;
        const start = now + ((session.start - minute + 1440) % 1440) * MINUTE;
        if (start - bar.time > s.leadMs) continue;
        const at = wallClock(start, s.offset);
        if (!inSession(session, at.minute, at.dow)) continue;
        const length = (session.end - session.start + 1440) % 1440 || 1440;
        out.push({ start, end: start + length * MINUTE, high: bar.high, low: bar.low });
    }
    return out;
}

/** What the layer paints: the windows and how. */
export interface MacroLayerData {
    /** `[start, end, high, low]` per window. */
    windows: Array<readonly [number, number, number, number]>;
    gap: number;
    color: string;
    style: LineStyle;
    width: number;
    label: string | null;
    labelPx: number;
    textColor: string;
}

export const macroLayerData = (st: MacroState, s: MacroSettings): MacroLayerData => ({
    windows: st.windows.map((w) => [w.start, w.end, w.high, w.low] as const),
    gap: s.gap,
    color: s.color,
    style: s.style,
    width: s.width,
    label: s.label,
    labelPx: s.labelPx,
    textColor: s.textColor,
});

/** The gap between the label and the top line, in pixels. */
const LABEL_GAP = 6;

/** The layer that paints the macros, on the price pane's own pixels. */
export function registerMacrosLayer(): void {
    registerRendererLayer({
        id: MACROS_TYPE,
        create() {
            let canvas: HTMLCanvasElement | null = null;
            return {
                mount(c) {
                    canvas = c;
                },
                render(args) {
                    const g = canvas?.getContext('2d');
                    if (!canvas || !g) return;
                    g.setTransform(1, 0, 0, 1, 0, 0);
                    g.clearRect(0, 0, canvas.width, canvas.height);
                    const d = args.data as MacroLayerData | null | undefined;
                    if (!d?.windows.length) return;
                    const dpr = args.coords.dpr || 1;
                    const w = canvas.width / dpr;
                    const { coords, scale, bounds } = args;
                    // An odd stroke width sits on a pixel's middle, an even one on its edge: both stay sharp.
                    const snap = (y: number): number => Math.round(y) + (d.width % 2 ? 0.5 : 0);
                    g.setTransform(dpr, 0, 0, dpr, 0, 0);
                    g.strokeStyle = d.color;
                    g.lineWidth = d.width;
                    g.setLineDash(d.style === 'dashed' ? [6, 4] : d.style === 'dotted' ? [d.width, 3] : []);
                    g.font = `${d.labelPx}px ${args.theme.fontFamily || 'sans-serif'}`;
                    g.fillStyle = d.textColor;
                    g.textAlign = 'center';
                    for (const [start, end, high, low] of d.windows) {
                        const x1 = Math.round(coords.timeToX(start));
                        const x2 = Math.round(coords.timeToX(end));
                        if (x2 < 0 || x1 > w) continue;
                        // An inverted scale puts the high at the bottom: the gap still opens away from the range.
                        const yHigh = coords.priceToY(high, scale, bounds);
                        const yLow = coords.priceToY(low, scale, bounds);
                        const up = yHigh <= yLow ? 1 : -1;
                        const yTop = snap(yHigh - up * d.gap);
                        const yBottom = snap(yLow + up * d.gap);
                        g.beginPath();
                        g.moveTo(x1, yTop);
                        g.lineTo(x2, yTop);
                        g.moveTo(x1, yBottom);
                        g.lineTo(x2, yBottom);
                        g.stroke();
                        if (d.label) {
                            g.textBaseline = up > 0 ? 'bottom' : 'top';
                            g.fillText(d.label, (x1 + x2) / 2, yTop - up * LABEL_GAP);
                        }
                    }
                },
            };
        },
    });
}

/** The macros on the chart, updated on every tick: the state stands at the last closed bar and the
 *  forming bar is folded into a copy, so the live window follows the price at once. */
export class MacrosIndicator implements NativeIndicator {
    private ctx: NativeIndicatorContext | null = null;
    private settings: MacroSettings | null = null;
    private state: MacroState = { prevIn: [], windows: [] };
    private closed = -1;
    private seen: { first: number; bar: OHLCV } | null = null;

    start(ctx: NativeIndicatorContext, inputs: Record<string, InputValue>): void {
        this.ctx = ctx;
        // Mounts the legend row: the layer paints everything else.
        ctx.emit({});
        this.setInputs(inputs);
    }

    onBars(): void {
        this.update();
    }

    onViewport(): void {}

    setInputs(inputs: Record<string, InputValue>): void {
        if (!this.ctx) return;
        this.settings = macroSettings(inputs, this.ctx.timeframe);
        this.closed = -1;
        this.update();
    }

    // Hidden or removed: the layer keeps its last payload, so clear it.
    suspend(): void {
        this.ctx?.pushData(null);
    }

    resume(): void {
        this.update();
    }

    stop(): void {
        this.ctx?.pushData(null);
        this.ctx = null;
    }

    private update(): void {
        const ctx = this.ctx;
        const s = this.settings;
        if (!ctx || !s) return;
        const bars = ctx.bars();
        const n = bars.length;
        const at = this.seen && bars[this.closed];
        // History landed in front, the bars were cut or a closed bar was healed: fold them again.
        if (this.closed < 0 || !at || bars[0]!.time !== this.seen!.first || at.time !== this.seen!.bar.time || at.high !== this.seen!.bar.high || at.low !== this.seen!.bar.low) {
            this.state = freshState(s);
            this.closed = -1;
        }
        for (let i = this.closed + 1; i <= n - 2; i++) stepMacros(this.state, bars[i]!, s);
        if (n >= 2) {
            this.closed = n - 2;
            this.seen = { first: bars[0]!.time, bar: bars[n - 2]! };
        }
        const last = bars[n - 1];
        const view = last ? cloneState(this.state) : this.state;
        if (last) {
            stepMacros(view, last, s);
            view.windows.unshift(...upcomingMacros(last, s));
        }
        ctx.pushData(macroLayerData(view, s));
    }
}

export function macrosDescriptor(): NativeIndicatorDescriptor {
    return {
        type: MACROS_TYPE,
        title: msg('desktop.macros.title', 'Macros'),
        paneHint: 'price',
        overlay: true,
        waitsForHistory: true,
        inputsSchema: macroInputs,
        defaultInputs: () => defaults(INPUTS),
        create: () => new MacrosIndicator(),
    };
}
