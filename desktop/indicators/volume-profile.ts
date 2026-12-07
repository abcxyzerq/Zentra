import {
    msg,
    registerRendererLayer,
    type NativeIndicator,
    type NativeIndicatorContext,
    type NativeIndicatorDescriptor,
    type InputValue,
    type OHLCV,
} from '../../src/plugin';
import { buildVpvrProfile, type VpvrProfile } from '../../src/renderers/native/vpvr/profile';
import { num, str, bool } from '../../src/core/native-indicators/classics/define';
import { COLOR, ZONES, schema, defaults, zoneOffset, wallClock, parseSession, inSession, timeframeSeconds, type Session } from './shared';

// A volume profile per trading period: each day, each session or each week gets its own
// volume-by-price rows, drawn from the period's first bar to the right, with its point of control
// across the period. Each bar's volume spreads over its high-low range. The rows paint on a layer
// of their own and never move the price scale.

export const VOLUME_PROFILE_TYPE = 'desktop.session-volume-profile';

const G = { settings: 'Settings', sessions: 'Sessions', style: 'Style' } as const;
const GROUPS = {
    [G.settings]: msg('desktop.volumeProfile.group.settings', 'Settings'),
    [G.sessions]: msg('desktop.volumeProfile.group.sessions', 'Sessions'),
    [G.style]: msg('desktop.volumeProfile.group.style', 'Style'),
};

/** The sessions a day splits into, in New York time; the trading day starts at 18:00. */
const SESSIONS = [
    ['asia', 'Asia', '1800-0300'],
    ['london', 'London', '0300-0800'],
    ['newyork', 'New York', '0800-1700'],
] as const;

const PERIODS = ['Session', 'Day', 'Week'] as const;
type Period = (typeof PERIODS)[number];

const INPUTS = schema(
    [
        { key: 'period', title: msg('desktop.volumeProfile.period', 'Profile per'), type: 'string', defval: 'Day', options: [...PERIODS], group: G.settings },
        { key: 'max_periods', title: msg('desktop.volumeProfile.maxPeriods', 'Profiles to show'), type: 'int', defval: 10, min: 1, max: 100, group: G.settings },
        { key: 'rows', title: msg('desktop.volumeProfile.rows', 'Rows'), type: 'int', defval: 24, min: 4, max: 200, group: G.settings },
        { key: 'value_area', title: msg('desktop.volumeProfile.valueArea', 'Value area %'), type: 'int', defval: 70, min: 10, max: 100, group: G.settings },
        { key: 'width', title: msg('desktop.volumeProfile.width', 'Width %'), type: 'int', defval: 60, min: 10, max: 100, group: G.settings, tooltip: msg('desktop.volumeProfile.width.tip', "How much of the period's width the largest row takes") },
        { key: 'tf_limit', title: msg('desktop.volumeProfile.tfLimit', 'Timeframe Limit'), type: 'timeframe', defval: '60', group: G.settings, tooltip: msg('desktop.volumeProfile.tfLimit.tip', 'Profiles do not appear on timeframes greater than this') },
        { key: 'tz', title: msg('desktop.volumeProfile.timezone', 'Timezone'), type: 'string', defval: 'America/New_York', options: [...ZONES], group: G.settings, tooltip: msg('desktop.volumeProfile.timezone.tip', 'Days start at 18:00 in this zone; sessions are read in it too') },
        ...SESSIONS.map(([id, name, session]) => ({ key: id, title: name, type: 'session' as const, defval: session, group: G.sessions })),
        { key: 'up_color', title: msg('desktop.volumeProfile.upColor', 'Up volume'), type: 'color', defval: COLOR.teal, group: G.style },
        { key: 'down_color', title: msg('desktop.volumeProfile.downColor', 'Down volume'), type: 'color', defval: COLOR.red, group: G.style },
        { key: 'show_poc', title: msg('desktop.volumeProfile.showPoc', 'Point of control'), type: 'bool', defval: true, group: G.style, inline: 'POC' },
        { key: 'poc_color', title: '', type: 'color', defval: COLOR.yellow, group: G.style, inline: 'POC' },
        { key: 'show_va', title: msg('desktop.volumeProfile.showVa', 'Value area high and low'), type: 'bool', defval: true, group: G.style, inline: 'VA' },
        { key: 'va_color', title: '', type: 'color', defval: COLOR.blue, group: G.style, inline: 'VA' },
    ],
    GROUPS,
);

export const volumeProfileInputs = () => INPUTS;

export interface ProfileSettings {
    drawable: boolean;
    period: Period;
    maxPeriods: number;
    rows: number;
    valueArea: number;
    width: number;
    offset: (t: number) => number;
    sessions: Session[];
    upColor: string;
    downColor: string;
    pocColor: string | null;
    vaColor: string | null;
}

export function profileSettings(inputs: Record<string, InputValue>, chartTimeframe: string): ProfileSettings {
    const d = defaults(INPUTS);
    const s = (key: string) => str(inputs, key, String(d[key]));
    const n = (key: string) => num(inputs, key, Number(d[key]));
    const b = (key: string) => bool(inputs, key, d[key] === true);
    const period = (PERIODS as readonly string[]).includes(s('period')) ? (s('period') as Period) : 'Day';
    return {
        drawable: timeframeSeconds(chartTimeframe) <= timeframeSeconds(s('tf_limit') || chartTimeframe),
        period,
        maxPeriods: Math.min(100, Math.max(1, Math.round(n('max_periods')))),
        rows: Math.min(200, Math.max(4, Math.round(n('rows')))),
        valueArea: Math.min(1, Math.max(0.1, n('value_area') / 100)),
        width: Math.min(1, Math.max(0.1, n('width') / 100)),
        offset: zoneOffset(s('tz')),
        sessions: SESSIONS.map(([id]) => parseSession(s(id))).filter((x): x is Session => x !== null),
        upColor: s('up_color'),
        downColor: s('down_color'),
        pocColor: b('show_poc') ? s('poc_color') : null,
        vaColor: b('show_va') ? s('va_color') : null,
    };
}

const MINUTE = 60_000;
const HOUR = 3_600_000;
const DAY = 86_400_000;
/** The trading day rolls over at 18:00 in the chosen zone. */
const ROLLOVER = 18 * HOUR;

const mod = (a: number, n: number): number => ((a % n) + n) % n;

/** The bars one profile covers: `[i0, i1]`, from `start` to its nominal `end` (both ms). */
export interface ProfilePeriod {
    key: string;
    start: number;
    end: number;
    i0: number;
    i1: number;
}

/** The period a bar belongs to, or null when it sits outside every session. */
function periodOf(t: number, s: ProfileSettings): Omit<ProfilePeriod, 'i0' | 'i1'> | null {
    const local = t + s.offset(t);
    if (s.period === 'Session') {
        const { minute, dow } = wallClock(t, s.offset);
        for (let i = 0; i < s.sessions.length; i++) {
            const session = s.sessions[i]!;
            if (!inSession(session, minute, dow)) continue;
            const start = t - ((minute - session.start + 1440) % 1440) * MINUTE - mod(local, MINUTE);
            const length = (session.end - session.start + 1440) % 1440 || 1440;
            // Keyed by the session's own start, so an overnight session stays one period.
            return { key: `s${i}:${start / MINUTE}`, start, end: start + length * MINUTE };
        }
        return null;
    }
    const shifted = local - ROLLOVER;
    const day = Math.floor(shifted / DAY);
    // Day 0 (1 Jan 1970) was a Thursday: `day + 4` counts from Sunday, where a week begins.
    const first = s.period === 'Week' ? day - mod(day + 4, 7) : day;
    const start = t - (shifted - first * DAY);
    return { key: `${s.period}:${first}`, start, end: start + (s.period === 'Week' ? 7 : 1) * DAY };
}

/** The last `maxPeriods` periods of `bars`, oldest first. Walks back from the newest bar only as far as it needs. */
export function profilePeriods(bars: readonly OHLCV[], s: ProfileSettings): ProfilePeriod[] {
    const out: ProfilePeriod[] = [];
    if (!s.drawable) return out;
    let cur: ProfilePeriod | null = null;
    for (let i = bars.length - 1; i >= 0; i--) {
        const p = periodOf(bars[i]!.time, s);
        if (!p) continue;
        if (cur && cur.key === p.key) {
            cur.i0 = i;
            continue;
        }
        if (out.length === s.maxPeriods) break;
        cur = { ...p, i0: i, i1: i };
        out.push(cur);
    }
    return out.reverse();
}

/** What the layer paints: each period's span and profile, and how. */
export interface ProfileLayerData {
    profiles: Array<{ start: number; end: number; profile: VpvrProfile }>;
    width: number;
    upColor: string;
    downColor: string;
    pocColor: string | null;
    vaColor: string | null;
}

/** Row opacity inside and outside the value area. */
const VA_ALPHA = 0.5;
const OUTSIDE_ALPHA = 0.22;

function paintProfile(g: CanvasRenderingContext2D, x1: number, x2: number, p: VpvrProfile, d: ProfileLayerData, yOf: (price: number) => number): void {
    const maxW = (x2 - x1) * d.width;
    if (maxW <= 0) return;
    for (let k = 0; k < p.rows.length; k++) {
        const row = p.rows[k]!;
        const total = row.up + row.down;
        if (total <= 0) continue;
        const yTop = yOf(row.price + p.rowH);
        const h = Math.max(1, yOf(row.price) - yTop - 1);
        const w = (total / p.maxTotal) * maxW;
        const upW = (row.up / total) * w;
        g.globalAlpha = k >= p.vaFrom && k <= p.vaTo ? VA_ALPHA : OUTSIDE_ALPHA;
        g.fillStyle = d.upColor;
        g.fillRect(x1, yTop, upW, h);
        g.fillStyle = d.downColor;
        g.fillRect(x1 + upW, yTop, w - upW, h);
    }
    g.globalAlpha = 1;
    const line = (price: number, color: string, dash: number[]): void => {
        const y = Math.round(yOf(price)) + 0.5;
        g.strokeStyle = color;
        g.setLineDash(dash);
        g.beginPath();
        g.moveTo(x1, y);
        g.lineTo(x2, y);
        g.stroke();
    };
    g.lineWidth = 1;
    if (d.vaColor) {
        line(p.min + (p.vaTo + 1) * p.rowH, d.vaColor, [4, 3]);
        line(p.min + p.vaFrom * p.rowH, d.vaColor, [4, 3]);
    }
    if (d.pocColor) line(p.min + (p.poc + 0.5) * p.rowH, d.pocColor, []);
    g.setLineDash([]);
}

/** The layer that paints the profiles, on the price pane's own pixels. */
export function registerVolumeProfileLayer(): void {
    registerRendererLayer({
        id: VOLUME_PROFILE_TYPE,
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
                    const d = args.data as ProfileLayerData | null | undefined;
                    if (!d?.profiles.length) return;
                    const { coords, scale, bounds } = args;
                    const dpr = coords.dpr || 1;
                    const w = canvas.width / dpr;
                    g.setTransform(dpr, 0, 0, dpr, 0, 0);
                    g.save();
                    g.beginPath();
                    g.rect(0, bounds.top, w, bounds.height);
                    g.clip();
                    const yOf = (price: number): number => coords.priceToY(price, scale, bounds);
                    for (const { start, end, profile } of d.profiles) {
                        const x1 = Math.round(coords.timeToX(start));
                        const x2 = Math.round(coords.timeToX(end));
                        if (x2 < 0 || x1 > w) continue;
                        paintProfile(g, x1, x2, profile, d, yOf);
                    }
                    g.restore();
                },
            };
        },
    });
}

/** The profiles on the chart. A closed period's profile is kept; only the forming one is bucketed again on a tick. */
export class VolumeProfileIndicator implements NativeIndicator {
    private ctx: NativeIndicatorContext | null = null;
    private settings: ProfileSettings | null = null;
    private cache = new Map<string, VpvrProfile | null>();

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
        this.settings = profileSettings(inputs, this.ctx.timeframe);
        this.cache.clear();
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
        const periods = profilePeriods(bars, s);
        const next = new Map<string, VpvrProfile | null>();
        const profiles: ProfileLayerData['profiles'] = [];
        periods.forEach((p, i) => {
            // A closed period is keyed by its bars' span, so healed or extended history rebuilds it.
            const id = `${p.key}|${bars[p.i0]!.time}|${bars[p.i1]!.time}|${p.i1 - p.i0}`;
            const forming = i === periods.length - 1;
            const profile = !forming && this.cache.has(id) ? this.cache.get(id)! : buildVpvrProfile(bars, p.i0, p.i1, s.rows, s.valueArea);
            if (!forming) next.set(id, profile);
            if (profile) profiles.push({ start: p.start, end: p.end, profile });
        });
        this.cache = next;
        ctx.pushData({ profiles, width: s.width, upColor: s.upColor, downColor: s.downColor, pocColor: s.pocColor, vaColor: s.vaColor } satisfies ProfileLayerData);
    }
}

export function volumeProfileDescriptor(): NativeIndicatorDescriptor {
    return {
        type: VOLUME_PROFILE_TYPE,
        title: msg('desktop.volumeProfile.title', 'Session Volume Profile'),
        shortTitle: msg('desktop.volumeProfile.shortTitle', 'SVP'),
        paneHint: 'price',
        overlay: true,
        waitsForHistory: true,
        inputsSchema: volumeProfileInputs,
        defaultInputs: () => defaults(INPUTS),
        create: () => new VolumeProfileIndicator(),
    };
}
